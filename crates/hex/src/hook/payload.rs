//! Maps a client hook payload onto the console's [`HookInput`].

use serde_json::{Map, Value};

use crate::console::model::{HookEvent, HookInput};

/// The client's question tool, whose answer is the human's turn.
const QUESTION_TOOL: &str = "AskUserQuestion";

/// A string field of `map`; a boolean becomes `true` or `false`, anything else is empty.
fn text(map: &Map<String, Value>, key: &str) -> String {
    match map.get(key) {
        Some(Value::String(value)) => value.clone(),
        Some(Value::Bool(value)) => value.to_string(),
        _ => String::new(),
    }
}

fn object<'a>(map: &'a Map<String, Value>, key: &str) -> Option<&'a Map<String, Value>> {
    map.get(key).and_then(Value::as_object)
}

/// The question tool's answers, one per line; empty for any other shape.
///
/// An option the human picks is the human's answer as much as typed text is.
/// A key, a question or any field beside `answers` is the agent's and is never
/// returned.
fn answers(tool_response: &Map<String, Value>) -> String {
    let Some(answers) = object(tool_response, "answers") else {
        return String::new();
    };
    answers
        .values()
        .filter_map(Value::as_str)
        .filter(|value| !value.trim().is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

/// The input for `event` built from the client's `payload`, or `None` without a session id.
pub(super) fn input(event: HookEvent, payload: &Map<String, Value>) -> Option<HookInput> {
    let session_id = text(payload, "session_id");
    if session_id.is_empty() {
        return None;
    }
    let mut input = HookInput::new(event, session_id);
    let empty = Map::new();
    let tool_input = object(payload, "tool_input").unwrap_or(&empty);
    let tool_response = object(payload, "tool_response").unwrap_or(&empty);
    input.source = text(payload, "source");
    input.prompt_id = text(payload, "prompt_id");
    input.prompt = match text(payload, "prompt") {
        prompt if prompt.is_empty() => text(tool_input, "prompt"),
        prompt => prompt,
    };
    input.agent_id = text(payload, "agent_id");
    input.agent_type = text(payload, "agent_type");
    input.tool_name = text(payload, "tool_name");
    input.tool_use_id = text(payload, "tool_use_id");
    input.cwd = text(payload, "cwd");
    input.path = match text(tool_input, "file_path") {
        path if path.is_empty() => text(tool_input, "path"),
        path => path,
    };
    input.command = text(tool_input, "command");
    input.subagent_type = text(tool_input, "subagent_type");
    input.agent_result = text(tool_response, "agentId");
    if input.tool_name == QUESTION_TOOL {
        input.answer = answers(tool_response);
    }
    input.stop_hook_active = text(payload, "stop_hook_active");
    input.notification_type = text(payload, "notification_type");
    Some(input)
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::input;
    use crate::console::model::HookEvent;

    fn map(value: &Value) -> serde_json::Map<String, Value> {
        value.as_object().cloned().unwrap_or_default()
    }

    #[test]
    fn tool_fields_are_lifted_out_of_tool_input() {
        let payload = map(&json!({
            "session_id": "s", "tool_name": "Edit", "tool_use_id": "t1",
            "tool_input": {"file_path": "/a.md", "command": "ls", "subagent_type": "x", "prompt": "do"},
            "stop_hook_active": true
        }));
        let got = input(HookEvent::PreToolUse, &payload).unwrap_or_else(|| panic!("no input"));
        assert_eq!(
            (
                got.path.as_str(),
                got.command.as_str(),
                got.subagent_type.as_str()
            ),
            ("/a.md", "ls", "x")
        );
        assert_eq!(
            (got.prompt.as_str(), got.stop_hook_active.as_str()),
            ("do", "true")
        );
    }

    fn answer_of(tool_name: &str, tool_input: &Value, tool_response: &Value) -> String {
        let payload = map(&json!({"session_id": "s", "tool_name": tool_name,
            "tool_use_id": "t1", "tool_input": tool_input, "tool_response": tool_response}));
        input(HookEvent::PostToolUse, &payload)
            .unwrap_or_else(|| panic!("no input"))
            .answer
    }

    fn offered() -> Value {
        json!({"questions": [
            {"question": "Proceed?", "options": [{"label": "Approve abc123"}, {"label": "Stop"}]},
            {"question": "Why?", "options": [{"label": "Other"}, {"label": "Yes, go"}]}
        ]})
    }

    #[test]
    fn a_picked_or_typed_answer_is_witnessed_never_a_question() {
        let response =
            json!({"answers": {"Proceed?": "Approve abc123", "Why?": "typed by me", "Blank": " "}});
        let got = answer_of("AskUserQuestion", &offered(), &response);
        assert_eq!(got.lines().count(), 2, "{got}");
        assert!(got.contains("Approve abc123") && got.contains("typed by me"));
        assert!(!got.contains("Proceed?"));
    }

    #[test]
    fn an_unknown_response_shape_witnesses_nothing() {
        for response in [
            json!("Approve"),
            json!({"answer": "typed by me"}),
            json!({"answers": "typed by me"}),
            json!({"answers": {"Proceed?": ["typed by me"]}}),
            json!(null),
        ] {
            assert_eq!(
                answer_of("AskUserQuestion", &offered(), &response),
                "",
                "{response}"
            );
        }
        let typed = json!({"answers": {"Proceed?": "typed by me"}});
        assert_eq!(answer_of("Read", &offered(), &typed), "", "another tool");
    }

    #[test]
    fn a_payload_without_a_session_id_gives_no_input() {
        assert!(input(HookEvent::Stop, &map(&json!({"cwd": "/"}))).is_none());
    }
}
