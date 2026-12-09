import { installDelegation } from "./core/actions.ts";
import { installAnchors } from "./core/anchor.ts";
import { startConnection } from "./core/connection.ts";
import { socketUrl } from "./core/element.ts";
import { installMarkdown } from "./core/markdown.ts";
import { installMorph } from "./core/morph.ts";
import { HexActivity } from "./elements/hex-activity.ts";
import { HexButton } from "./elements/hex-button.ts";
import { HexCallout } from "./elements/hex-callout.ts";
import { HexChoice } from "./elements/hex-choice.ts";
import { HexComposer } from "./elements/hex-composer.ts";
import { HexDag } from "./elements/hex-dag.ts";
import { HexDecision } from "./elements/hex-decision.ts";
import { loadDiagram } from "./elements/hex-diagram-load.ts";
import { HexError } from "./elements/hex-error.ts";
import { HexFormats } from "./elements/hex-formats.ts";
import { HexInbox } from "./elements/hex-inbox.ts";
import { HexMatrix } from "./elements/hex-matrix.ts";
import { HexOption } from "./elements/hex-option.ts";
import { HexPalette } from "./elements/hex-palette.ts";
import { HexPill } from "./elements/hex-pill.ts";
import { HexRecordHeader } from "./elements/hex-record-header.ts";
import { HexRecords } from "./elements/hex-records.ts";
import { HexShell } from "./elements/hex-shell.ts";
import { HexStatus } from "./elements/hex-status.ts";
import { HexStep } from "./elements/hex-step.ts";
import { HexTabs } from "./elements/hex-tabs.ts";
import { HexTime } from "./elements/hex-time.ts";
import { HexThread, wire as wireThreads } from "./elements/hex-thread.ts";
import { registerAgentBoard } from "./parts/agent-board.ts";
import { registerClarify } from "./parts/clarify.ts";
import { registerCommentTarget } from "./parts/comment-target.ts";
import { registerCopy } from "./parts/copy.ts";
import { registerRecordNav } from "./parts/record-nav.ts";
import { registerRecordsLive } from "./parts/records-live.ts";
import { registerRecordsTable } from "./parts/records-table.ts";
import { registerTabs } from "./parts/tabs.ts";

window.addEventListener("unhandledrejection", (event) => {
  console.error("unhandled rejection", event.reason);
});

// The directive elements with script, hex-error, then the chrome.
const ELEMENTS: readonly (readonly [string, CustomElementConstructor])[] = [
  ["hex-pill", HexPill],
  ["hex-callout", HexCallout],
  ["hex-choice", HexChoice],
  ["hex-option", HexOption],
  ["hex-decision", HexDecision],
  ["hex-button", HexButton],
  ["hex-dag", HexDag],
  ["hex-step", HexStep],
  ["hex-tabs", HexTabs],
  ["hex-formats", HexFormats],
  ["hex-matrix", HexMatrix],
  ["hex-records", HexRecords],
  ["hex-error", HexError],
  ["hex-shell", HexShell],
  ["hex-status", HexStatus],
  ["hex-palette", HexPalette],
  ["hex-thread", HexThread],
  ["hex-composer", HexComposer],
  ["hex-inbox", HexInbox],
  ["hex-record-header", HexRecordHeader],
  ["hex-activity", HexActivity],
  ["hex-time", HexTime],
];

for (const [tag, constructor] of ELEMENTS) customElements.define(tag, constructor);

registerAgentBoard();
registerCopy();
registerTabs();
registerClarify();
registerRecordNav();
registerRecordsTable();
registerRecordsLive();
registerCommentTarget();
wireThreads();
installDelegation(document);
startConnection(socketUrl());
installMorph();
installAnchors();
installMarkdown();
loadDiagram();
