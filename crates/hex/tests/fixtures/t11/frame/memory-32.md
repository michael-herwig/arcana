# Frame memory record

## m00

```mermaid
classDiagram
  accTitle: Record model
  accDescr: A record holds blocks; a decision is one kind of block.
  class Record {
    +path: String
    +blocks() Vec~Block~
  }
  class Block {
    <<interface>>
    +id() String
  }
  class Decision {
    +options: Vec~Option~
  }
  Record "1" *-- "many" Block
  Block <|.. Decision
```

## m01

```mermaid
erDiagram
  accTitle: Comment store
  accDescr: A record has many threads; a thread has many comments.
  RECORD ||--o{ THREAD : has
  THREAD ||--|{ COMMENT : holds
  RECORD {
    string path PK
    int proj_version
  }
  THREAD {
    string id PK
    string record_path FK
  }
  COMMENT {
    string id PK
    string thread_id FK
    string body
  }
```

## m02

```mermaid
flowchart LR
  accTitle: Answer path
  accDescr: The owner's answer reaches the agent through the gate.
  subgraph console["Console"]
    Q["Decision card"]:::human
  end
  Q -->|answer| G{"Signed?"}
  G -->|yes| A["Agent resumes"]:::agent
  G -.->|no| Q
```

## m03

```mermaid
flowchart TD
  accTitle: Release activity
  accDescr: Build and test run in parallel; release waits for both.
  S(["Start"]) --> fork1["fork"]
  fork1 --> B["Build"]
  fork1 --> T["Test"]
  B --> join1["join"]
  T --> join1
  join1 --> R{"All green?"}
  R -->|yes| P["Publish"]
  R -->|no| X(["Stop"])
```

## m04

```mermaid
flowchart TB
  accTitle: Console containers
  accDescr: The agent talks MCP to hex mcp, which serves the page.
  dev["Developer [Person]"]:::human
  agent["Coding agent [Software System]"]:::agent
  subgraph hex["hex (single binary)"]
    mcp["hex mcp [Container: Rust]"]
    web["Console page [Container: HTML, SVG]"]
  end
  agent -->|"MCP over stdio"| mcp
  mcp -->|"HTTP and WebSocket"| web
  dev -->|"reads, answers"| web
```

## m05

```mermaid
sequenceDiagram
  accTitle: Pairing
  accDescr: The browser pairs once, then every call carries the cookie.
  autonumber
  participant B as Browser
  participant G as Gate
  B->>G: GET /pair?code
  G-->>B: Set-Cookie
  B->>G: POST /answer
  alt signature valid
    G-->>B: 204
  else invalid
    G-->>B: 403
  end
```

## m06

```mermaid
stateDiagram-v2
  accTitle: Plan step lifecycle
  accDescr: A step waits, runs, and ends done or failed; a failed step can retry.
  [*] --> pending
  pending --> active: claimed
  active --> done: tests pass
  active --> failed: tests fail
  failed --> active: retry
  done --> [*]
```

## m07

```mermaid
flowchart LR
  accTitle: Diagram rendering path
  accDescr: Source passes the gate, the engine lays it out, our emitter writes SVG, and the page shows it.
  src["Mermaid source"] --> gate{"Gate passes?"}
  gate -->|no| pill["Source and pill"]
  gate -->|yes| eng["Engine: parse and layout"]
  eng --> ir{"IR within caps?"}
  ir -->|no| pill
  ir -->|yes| emit["Own emitter: SVG and labels"]
  emit --> page["Page shows it"]
```

## m08

```mermaid
graph TD
    subgraph W1["Wave 1 — parallel"]
        T9P1[T9P1 golden-only testkit]
        T9P2[T9P2 pytest, tasks, workflows]
    end
    subgraph W2["Wave 2"]
        T9P3[T9P3 runtime strings]
    end
    subgraph W3["Wave 3"]
        T9P4[T9P4 deletion, last commit]
    end
    T9P1 --> T9P3
    T9P2 --> T9P3
    T9P3 --> T9P4
    T9P1 --> T9P4
    T9P2 --> T9P4
```

## m09

```mermaid
graph TD
  subgraph Wave1
    WP1[WP 1 · protocol.md · L · panel]
    WP2[WP 2 · config + memory · S · light]
    WP3[WP 3 · workers + personas · S · light]
  end
  subgraph Wave2
    WP4[WP 4 · hex-plan · M · light]
    WP5[WP 5 · hex-execute · M · light]
    WP6[WP 6 · hex-review · S · self]
  end
  subgraph Wave3
    WP7[WP 7 · DESIGN + CHANGELOG + adr_0010 · M · panel]
  end
  WP1 --> WP4
  WP1 --> WP5
  WP1 --> WP6
  WP3 --> WP5
  WP1 --> WP7
  WP2 --> WP7
  WP3 --> WP7
  WP4 --> WP7
  WP5 --> WP7
  WP6 --> WP7
```

## m10

```mermaid
classDiagram
  accTitle: Record model
  accDescr: A record holds blocks; a decision is one kind of block.
  class Record {
    +path: String
    +blocks() Vec~Block~
  }
  class Block {
    <<interface>>
    +id() String
  }
  class Decision {
    +options: Vec~Option~
  }
  Record "1" *-- "many" Block
  Block <|.. Decision
```

## m11

```mermaid
erDiagram
  accTitle: Comment store
  accDescr: A record has many threads; a thread has many comments.
  RECORD ||--o{ THREAD : has
  THREAD ||--|{ COMMENT : holds
  RECORD {
    string path PK
    int proj_version
  }
  THREAD {
    string id PK
    string record_path FK
  }
  COMMENT {
    string id PK
    string thread_id FK
    string body
  }
```

## m12

```mermaid
flowchart LR
  accTitle: Answer path
  accDescr: The owner's answer reaches the agent through the gate.
  subgraph console["Console"]
    Q["Decision card"]:::human
  end
  Q -->|answer| G{"Signed?"}
  G -->|yes| A["Agent resumes"]:::agent
  G -.->|no| Q
```

## m13

```mermaid
flowchart TD
  accTitle: Release activity
  accDescr: Build and test run in parallel; release waits for both.
  S(["Start"]) --> fork1["fork"]
  fork1 --> B["Build"]
  fork1 --> T["Test"]
  B --> join1["join"]
  T --> join1
  join1 --> R{"All green?"}
  R -->|yes| P["Publish"]
  R -->|no| X(["Stop"])
```

## m14

```mermaid
flowchart TB
  accTitle: Console containers
  accDescr: The agent talks MCP to hex mcp, which serves the page.
  dev["Developer [Person]"]:::human
  agent["Coding agent [Software System]"]:::agent
  subgraph hex["hex (single binary)"]
    mcp["hex mcp [Container: Rust]"]
    web["Console page [Container: HTML, SVG]"]
  end
  agent -->|"MCP over stdio"| mcp
  mcp -->|"HTTP and WebSocket"| web
  dev -->|"reads, answers"| web
```

## m15

```mermaid
sequenceDiagram
  accTitle: Pairing
  accDescr: The browser pairs once, then every call carries the cookie.
  autonumber
  participant B as Browser
  participant G as Gate
  B->>G: GET /pair?code
  G-->>B: Set-Cookie
  B->>G: POST /answer
  alt signature valid
    G-->>B: 204
  else invalid
    G-->>B: 403
  end
```

## m16

```mermaid
stateDiagram-v2
  accTitle: Plan step lifecycle
  accDescr: A step waits, runs, and ends done or failed; a failed step can retry.
  [*] --> pending
  pending --> active: claimed
  active --> done: tests pass
  active --> failed: tests fail
  failed --> active: retry
  done --> [*]
```

## m17

```mermaid
flowchart LR
  accTitle: Diagram rendering path
  accDescr: Source passes the gate, the engine lays it out, our emitter writes SVG, and the page shows it.
  src["Mermaid source"] --> gate{"Gate passes?"}
  gate -->|no| pill["Source and pill"]
  gate -->|yes| eng["Engine: parse and layout"]
  eng --> ir{"IR within caps?"}
  ir -->|no| pill
  ir -->|yes| emit["Own emitter: SVG and labels"]
  emit --> page["Page shows it"]
```

## m18

```mermaid
graph TD
    subgraph W1["Wave 1 — parallel"]
        T9P1[T9P1 golden-only testkit]
        T9P2[T9P2 pytest, tasks, workflows]
    end
    subgraph W2["Wave 2"]
        T9P3[T9P3 runtime strings]
    end
    subgraph W3["Wave 3"]
        T9P4[T9P4 deletion, last commit]
    end
    T9P1 --> T9P3
    T9P2 --> T9P3
    T9P3 --> T9P4
    T9P1 --> T9P4
    T9P2 --> T9P4
```

## m19

```mermaid
graph TD
  subgraph Wave1
    WP1[WP 1 · protocol.md · L · panel]
    WP2[WP 2 · config + memory · S · light]
    WP3[WP 3 · workers + personas · S · light]
  end
  subgraph Wave2
    WP4[WP 4 · hex-plan · M · light]
    WP5[WP 5 · hex-execute · M · light]
    WP6[WP 6 · hex-review · S · self]
  end
  subgraph Wave3
    WP7[WP 7 · DESIGN + CHANGELOG + adr_0010 · M · panel]
  end
  WP1 --> WP4
  WP1 --> WP5
  WP1 --> WP6
  WP3 --> WP5
  WP1 --> WP7
  WP2 --> WP7
  WP3 --> WP7
  WP4 --> WP7
  WP5 --> WP7
  WP6 --> WP7
```

## m20

```mermaid
classDiagram
  accTitle: Record model
  accDescr: A record holds blocks; a decision is one kind of block.
  class Record {
    +path: String
    +blocks() Vec~Block~
  }
  class Block {
    <<interface>>
    +id() String
  }
  class Decision {
    +options: Vec~Option~
  }
  Record "1" *-- "many" Block
  Block <|.. Decision
```

## m21

```mermaid
erDiagram
  accTitle: Comment store
  accDescr: A record has many threads; a thread has many comments.
  RECORD ||--o{ THREAD : has
  THREAD ||--|{ COMMENT : holds
  RECORD {
    string path PK
    int proj_version
  }
  THREAD {
    string id PK
    string record_path FK
  }
  COMMENT {
    string id PK
    string thread_id FK
    string body
  }
```

## m22

```mermaid
flowchart LR
  accTitle: Answer path
  accDescr: The owner's answer reaches the agent through the gate.
  subgraph console["Console"]
    Q["Decision card"]:::human
  end
  Q -->|answer| G{"Signed?"}
  G -->|yes| A["Agent resumes"]:::agent
  G -.->|no| Q
```

## m23

```mermaid
flowchart TD
  accTitle: Release activity
  accDescr: Build and test run in parallel; release waits for both.
  S(["Start"]) --> fork1["fork"]
  fork1 --> B["Build"]
  fork1 --> T["Test"]
  B --> join1["join"]
  T --> join1
  join1 --> R{"All green?"}
  R -->|yes| P["Publish"]
  R -->|no| X(["Stop"])
```

## m24

```mermaid
flowchart TB
  accTitle: Console containers
  accDescr: The agent talks MCP to hex mcp, which serves the page.
  dev["Developer [Person]"]:::human
  agent["Coding agent [Software System]"]:::agent
  subgraph hex["hex (single binary)"]
    mcp["hex mcp [Container: Rust]"]
    web["Console page [Container: HTML, SVG]"]
  end
  agent -->|"MCP over stdio"| mcp
  mcp -->|"HTTP and WebSocket"| web
  dev -->|"reads, answers"| web
```

## m25

```mermaid
sequenceDiagram
  accTitle: Pairing
  accDescr: The browser pairs once, then every call carries the cookie.
  autonumber
  participant B as Browser
  participant G as Gate
  B->>G: GET /pair?code
  G-->>B: Set-Cookie
  B->>G: POST /answer
  alt signature valid
    G-->>B: 204
  else invalid
    G-->>B: 403
  end
```

## m26

```mermaid
stateDiagram-v2
  accTitle: Plan step lifecycle
  accDescr: A step waits, runs, and ends done or failed; a failed step can retry.
  [*] --> pending
  pending --> active: claimed
  active --> done: tests pass
  active --> failed: tests fail
  failed --> active: retry
  done --> [*]
```

## m27

```mermaid
flowchart LR
  accTitle: Diagram rendering path
  accDescr: Source passes the gate, the engine lays it out, our emitter writes SVG, and the page shows it.
  src["Mermaid source"] --> gate{"Gate passes?"}
  gate -->|no| pill["Source and pill"]
  gate -->|yes| eng["Engine: parse and layout"]
  eng --> ir{"IR within caps?"}
  ir -->|no| pill
  ir -->|yes| emit["Own emitter: SVG and labels"]
  emit --> page["Page shows it"]
```

## m28

```mermaid
graph TD
    subgraph W1["Wave 1 — parallel"]
        T9P1[T9P1 golden-only testkit]
        T9P2[T9P2 pytest, tasks, workflows]
    end
    subgraph W2["Wave 2"]
        T9P3[T9P3 runtime strings]
    end
    subgraph W3["Wave 3"]
        T9P4[T9P4 deletion, last commit]
    end
    T9P1 --> T9P3
    T9P2 --> T9P3
    T9P3 --> T9P4
    T9P1 --> T9P4
    T9P2 --> T9P4
```

## m29

```mermaid
graph TD
  subgraph Wave1
    WP1[WP 1 · protocol.md · L · panel]
    WP2[WP 2 · config + memory · S · light]
    WP3[WP 3 · workers + personas · S · light]
  end
  subgraph Wave2
    WP4[WP 4 · hex-plan · M · light]
    WP5[WP 5 · hex-execute · M · light]
    WP6[WP 6 · hex-review · S · self]
  end
  subgraph Wave3
    WP7[WP 7 · DESIGN + CHANGELOG + adr_0010 · M · panel]
  end
  WP1 --> WP4
  WP1 --> WP5
  WP1 --> WP6
  WP3 --> WP5
  WP1 --> WP7
  WP2 --> WP7
  WP3 --> WP7
  WP4 --> WP7
  WP5 --> WP7
  WP6 --> WP7
```

## m30

```mermaid
classDiagram
  accTitle: Record model
  accDescr: A record holds blocks; a decision is one kind of block.
  class Record {
    +path: String
    +blocks() Vec~Block~
  }
  class Block {
    <<interface>>
    +id() String
  }
  class Decision {
    +options: Vec~Option~
  }
  Record "1" *-- "many" Block
  Block <|.. Decision
```

## m31

```mermaid
erDiagram
  accTitle: Comment store
  accDescr: A record has many threads; a thread has many comments.
  RECORD ||--o{ THREAD : has
  THREAD ||--|{ COMMENT : holds
  RECORD {
    string path PK
    int proj_version
  }
  THREAD {
    string id PK
    string record_path FK
  }
  COMMENT {
    string id PK
    string thread_id FK
    string body
  }
```
