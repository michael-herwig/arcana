//! Step attribution of subagents: the `Hex-Step:` line of an `Agent` prompt
//! follows the next `SubagentStart` of that type, first in first out, and the
//! agent id in the finished call's result corrects a wrong guess.

use std::collections::{BTreeMap, HashMap, VecDeque};

use crate::console::model::{ActiveAgent, ActiveAgents};

/// `Agent` calls remembered; past it the oldest bookkeeping is dropped, so a
/// session that never ends cannot grow the maps without bound.
const MAX_CALLS: usize = 1_024;

/// An agent that started and has not stopped.
#[derive(Debug, Default)]
struct Live {
    agent_type: String,
    /// The step its `cwd` placed it on, used when its prompt names none.
    placed: Option<String>,
    /// The tool call it runs now: call id and tool name.
    tool: Option<(String, String)>,
}

/// The step id on a line of its own in `prompt`.
pub(super) fn step_in_prompt(prompt: &str) -> Option<String> {
    prompt.lines().find_map(|line| {
        let id = line.trim().strip_prefix("Hex-Step:")?.trim();
        (!id.is_empty()).then(|| id.to_owned())
    })
}

#[derive(Debug, Default)]
pub(super) struct Attribution {
    /// Per agent type, the `Agent` calls no subagent has claimed, oldest first.
    queues: HashMap<String, VecDeque<String>>,
    /// `Agent` call id to its prompt's step.
    call_step: HashMap<String, Option<String>>,
    /// Agent id to the `Agent` call it was matched to.
    agent_call: HashMap<String, String>,
    /// `Agent` call id to the agent matched to it.
    call_agent: HashMap<String, String>,
    /// Agents that started and have not stopped.
    live: HashMap<String, Live>,
}

impl Attribution {
    /// An `Agent` call with `prompt`, of `agent_type`, entered the queue.
    pub(super) fn agent_call(&mut self, tool_use_id: &str, agent_type: &str, prompt: &str) {
        if self.call_step.len() >= MAX_CALLS {
            *self = Self::default();
        }
        self.call_step
            .insert(tool_use_id.to_owned(), step_in_prompt(prompt));
        self.queues
            .entry(agent_type.to_owned())
            .or_default()
            .push_back(tool_use_id.to_owned());
    }

    /// Marks `agent_id` live and matches it to the oldest call of its type.
    /// True when the agent was not live before.
    pub(super) fn start(&mut self, agent_id: &str, agent_type: &str) -> bool {
        if self.live.contains_key(agent_id) {
            return false;
        }
        self.live.insert(
            agent_id.to_owned(),
            Live {
                agent_type: agent_type.to_owned(),
                ..Live::default()
            },
        );
        if !self.agent_call.contains_key(agent_id)
            && let Some(call) = self
                .queues
                .get_mut(agent_type)
                .and_then(VecDeque::pop_front)
        {
            self.link(agent_id, &call);
        }
        true
    }

    /// Marks `agent_id` stopped. True when it was live.
    pub(super) fn stop(&mut self, agent_id: &str) -> bool {
        let was = self.live.remove(agent_id).is_some();
        if let Some(call) = self.agent_call.remove(agent_id) {
            self.call_agent.remove(&call);
            self.call_step.remove(&call);
        }
        was
    }

    /// The finished `Agent` call `tool_use_id` names `agent_id`: that agent
    /// takes the call's step, and an agent that held the call by guess takes
    /// the step this one held.
    pub(super) fn correct(&mut self, tool_use_id: &str, agent_id: &str) {
        if !self.call_step.contains_key(tool_use_id) {
            return;
        }
        for queue in self.queues.values_mut() {
            queue.retain(|call| call != tool_use_id);
        }
        let previous_call = self.agent_call.get(agent_id).cloned();
        let previous_agent = self.call_agent.get(tool_use_id).cloned();
        self.link(agent_id, tool_use_id);
        if let (Some(call), Some(agent)) = (previous_call, previous_agent)
            && agent != agent_id
        {
            self.link(&agent, &call);
        }
    }

    /// The step of `agent_id`'s call.
    pub(super) fn step_of(&self, agent_id: &str) -> Option<String> {
        self.call_step.get(self.agent_call.get(agent_id)?)?.clone()
    }

    /// Records the step `agent_id`'s `cwd` placed it on.
    pub(super) fn place(&mut self, agent_id: &str, step: Option<String>) {
        if let Some(live) = self.live.get_mut(agent_id) {
            live.placed = step;
        }
    }

    /// `agent_id` runs `tool_name` as call `tool_use_id` (`None` clears it
    /// when that call is the one running).
    pub(super) fn tool(&mut self, agent_id: &str, tool_use_id: &str, tool_name: Option<&str>) {
        let Some(live) = self.live.get_mut(agent_id) else {
            return;
        };
        match tool_name {
            Some(name) => live.tool = Some((tool_use_id.to_owned(), name.to_owned())),
            None if live.tool.as_ref().is_some_and(|(id, _)| id == tool_use_id) => {
                live.tool = None;
            }
            None => {}
        }
    }

    /// The live agents by the step each works on; an agent without a step is
    /// left out, and of two on one step the one with the smaller id stays.
    pub(super) fn active(&self) -> ActiveAgents {
        let sorted: BTreeMap<&String, &Live> = self.live.iter().collect();
        let mut by_step = BTreeMap::new();
        for (id, live) in sorted {
            let Some(step) = self.step_of(id).or_else(|| live.placed.clone()) else {
                continue;
            };
            by_step.entry(step).or_insert_with(|| ActiveAgent {
                agent_id: id.clone(),
                agent_type: live.agent_type.clone(),
                tool_name: live.tool.as_ref().map(|(_, name)| name.clone()),
            });
        }
        ActiveAgents { by_step }
    }

    fn link(&mut self, agent_id: &str, call: &str) {
        self.agent_call.insert(agent_id.to_owned(), call.to_owned());
        self.call_agent.insert(call.to_owned(), agent_id.to_owned());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_step_line_must_stand_alone() {
        assert_eq!(
            step_in_prompt("a\n  Hex-Step: T1.2 \nb").as_deref(),
            Some("T1.2")
        );
        assert_eq!(step_in_prompt("note Hex-Step: T9 inline"), None);
        assert_eq!(step_in_prompt("Hex-Step:"), None);
    }

    #[test]
    fn a_stopped_agent_frees_its_call() {
        let mut attribution = Attribution::default();
        attribution.agent_call("c1", "builder", "Hex-Step: A");
        assert!(attribution.start("a1", "builder"));
        assert_eq!(attribution.step_of("a1").as_deref(), Some("A"));
        assert!(attribution.stop("a1"));
        assert_eq!(attribution.step_of("a1"), None);
        assert!(!attribution.stop("a1"));
    }
}
