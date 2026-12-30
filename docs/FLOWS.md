# Contain: flows

How Contain acts, and only after you said yes. The diagrams are [Mermaid](https://mermaid.js.org).

## An action

```mermaid
flowchart TD
    A["A process, a file or an address<br/>(typed, or handed over by another app)"] --> B["Contain looks it up:<br/>name and start time"]
    B --> C["Pause, Resume, End, Force End,<br/>Quarantine or Block…"]
    C --> D["The dialog: what happens,<br/>and whether it can be undone"]
    D -- "Cancel" --> E["Nothing happens"]
    D -- "the action by name:<br/>Pause, Block…" --> F{"Still the same process?"}
    F -- "no: the pid is another program" --> G["Refused, nothing done"]
    F -- "yes" --> H["Done, on a thread"]
    H --> I["A line in the journal"]
```

## Handed over by another app

```mermaid
flowchart TD
    A["Contain… in Scout, Redline or Relay<br/>(on a process, a file or an address)"] --> B["Patina opens Contain:<br/>compiled in, or contain --patina-module"]
    B --> C["What to act on is filled in;<br/>nothing is done"]
    C --> D["Your click on an action,<br/>then the dialog, as above"]
    E["Patina's AI mode"] -. "never reaches Contain" .-> B
```

## Undo

```mermaid
flowchart TD
    A["The journal"] --> B{"The action"}
    B -- "Paused" --> C["Resume…: SIGCONT,<br/>after the start time is checked"]
    B -- "Quarantined" --> D["Restore…: back where it was,<br/>with its old permissions;<br/>refused if something took its place"]
    B -- "Blocked" --> E["Unblock…: pf reloaded without it;<br/>macOS asks for the password"]
    B -- "Ended" --> F["Cannot be undone"]
```
