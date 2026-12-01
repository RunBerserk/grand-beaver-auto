//! Traffic signals for every junction in the city, driven by the trained DRL policy.

use std::cmp::Ordering;

use drl_intersection::agent::Agent;
use drl_intersection::intersection::{Action, MIN_GREEN, OBS_DIM, Phase, TAU};

use crate::city::N_ROADS;

const YELLOW: f32 = 1.0;
const HACK_YELLOW: f32 = 0.35;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Signal {
    Green,
    Yellow,
    Red,
}

#[derive(Clone, Debug)]
pub struct Junction {
    pub phase: Phase,
    pub time_in_phase: f32,
    /// Remaining yellow time before the phase flips (0 = steady).
    pub yellow: f32,
    /// Forced phase from the player's signal hack and its remaining time.
    pub hack: Option<(Phase, f32)>,
    /// Queues N/S/E/W seen at the last decision.
    pub queues: [u32; 4],
    pub wants: Phase,
}

impl Junction {
    fn new(phase: Phase, time: f32) -> Self {
        Self {
            phase,
            time_in_phase: time,
            yellow: 0.0,
            hack: None,
            queues: [0; 4],
            wants: phase,
        }
    }

    pub fn signal(&self, vertical: bool) -> Signal {
        let mine = (self.phase == Phase::NsGreen) == vertical;
        match (mine, self.yellow > 0.0) {
            (true, false) => Signal::Green,
            (true, true) => Signal::Yellow,
            (false, _) => Signal::Red,
        }
    }

    fn observation(&self) -> [f32; OBS_DIM] {
        let q = self.queues;
        let (ns, ew) = match self.phase {
            Phase::NsGreen => (1.0, 0.0),
            Phase::EwGreen => (0.0, 1.0),
        };
        [
            q[0] as f32 / 5.0,
            q[1] as f32 / 5.0,
            q[2] as f32 / 5.0,
            q[3] as f32 / 5.0,
            ns,
            ew,
            (self.time_in_phase / MIN_GREEN).min(2.0),
        ]
    }

    fn apply(&mut self, desired: Phase) {
        self.wants = desired;
        if self.yellow > 0.0 {
            self.yellow -= TAU;
            if self.yellow <= 0.0 {
                self.yellow = 0.0;
                self.phase = other(self.phase);
                self.time_in_phase = 0.0;
            }
            return;
        }
        let forced = self.hack.is_some();
        if desired != self.phase && (self.time_in_phase >= MIN_GREEN || forced) {
            self.yellow = if forced { HACK_YELLOW } else { YELLOW };
        }
        self.time_in_phase += TAU;
    }
}

fn other(p: Phase) -> Phase {
    match p {
        Phase::NsGreen => Phase::EwGreen,
        Phase::EwGreen => Phase::NsGreen,
    }
}

pub struct Lights {
    pub junctions: Vec<Junction>,
    agent: Option<Agent>,
    accum: f32,
}

impl Lights {
    pub fn new() -> Self {
        let agent = Agent::try_load();
        let junctions = (0..N_ROADS * N_ROADS)
            .map(|i| {
                let phase = if i % 2 == 0 {
                    Phase::NsGreen
                } else {
                    Phase::EwGreen
                };
                Junction::new(phase, (i % 5) as f32 * 0.4)
            })
            .collect();
        Self {
            junctions,
            agent,
            accum: 0.0,
        }
    }

    pub fn policy_loaded(&self) -> bool {
        self.agent.is_some()
    }

    /// Advance signals at the policy's fixed step. `queues` is called once per decision tick
    /// to refresh every junction's N/S/E/W queue counts.
    pub fn update(&mut self, dt: f32, mut queues: impl FnMut(&mut [Junction])) {
        self.accum += dt;
        let mut ticks = 0;
        while self.accum >= TAU && ticks < 4 {
            self.accum -= TAU;
            ticks += 1;
            queues(&mut self.junctions);
            let actions = match &self.agent {
                Some(agent) => {
                    let obs: Vec<_> = self.junctions.iter().map(Junction::observation).collect();
                    agent
                        .act_batch(&obs)
                        .into_iter()
                        .map(action_phase)
                        .collect()
                }
                None => self.junctions.iter().map(max_pressure).collect::<Vec<_>>(),
            };
            for (j, policy_phase) in self.junctions.iter_mut().zip(actions) {
                let desired = match &mut j.hack {
                    Some((phase, t)) => {
                        *t -= TAU;
                        let phase = *phase;
                        if *t <= 0.0 {
                            j.hack = None;
                        }
                        phase
                    }
                    None => policy_phase,
                };
                j.apply(desired);
            }
        }
        if ticks == 4 {
            self.accum = 0.0;
        }
    }

    /// Player signal hack: force green for one axis for a few seconds.
    pub fn hack(&mut self, id: usize, vertical: bool, seconds: f32) {
        let phase = if vertical {
            Phase::NsGreen
        } else {
            Phase::EwGreen
        };
        if let Some(j) = self.junctions.get_mut(id) {
            j.hack = Some((phase, seconds));
        }
    }
}

fn action_phase(a: Action) -> Phase {
    match a {
        Action::NsGreen => Phase::NsGreen,
        Action::EwGreen => Phase::EwGreen,
    }
}

/// Fallback when no trained policy exists: green the busier axis.
fn max_pressure(j: &Junction) -> Phase {
    let ns = j.queues[0] + j.queues[1];
    let ew = j.queues[2] + j.queues[3];
    match ns.cmp(&ew) {
        Ordering::Equal => j.phase,
        Ordering::Greater => Phase::NsGreen,
        Ordering::Less => Phase::EwGreen,
    }
}
