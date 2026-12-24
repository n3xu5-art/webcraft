# The backend: collections, flows and services

This page shows how to keep data in collections, build flows that run when something happens, and see a flow as blocks or as nodes.
`webcraft-cli serve` runs what you build ([Running a site with `serve`](serving.md)).

## What you need

A site open in WebCraft. Open the Backend area with View › Backend. Press F6 to move between areas.

## The parts

- A **collection** holds rows. Each field has a name and a kind.
- A **flow** is what happens when its trigger fires. It is a chain of nodes.
- A **service** is a named part of the backend that owns its own collections and flows. A small site has none: everything is one
  service and WebCraft never mentions services.
- **Sign-in** and **roles** are in the same list. [Sign-in](sign-in.md) covers them.

The Backend area has the list on the left, the picked flow in the middle (as blocks or as nodes), and an inspector on the right.

<!-- screenshot: the Backend area with a flow shown as blocks -->

## Collections and fields

1. In the list, press Insert (the Insert key) and choose A collection. Type its name. A name starts with a to z and uses a to z,
   0 to 9 and `_`, up to 32 characters.
2. With the collection picked, press Insert again and choose A field. Pick its kind: Text, Long text, Email, Address, Number, Yes or
   no, Date, Date and time, Choice, Reference (a row of another collection), List or Person.
3. Set the field's limits in the inspector: longest, smallest, largest, whole numbers only, options (one per line), Required.
   Unique says that no two rows may have the same value, such as one contact for each email.
4. F2 renames. Delete removes, and is refused while something uses it, with the reason.

## Flows and triggers

1. Press Insert in the list and choose A flow.
2. Pick the flow. In the inspector, choose its Trigger:
   - **A form is sent.** Forms name the flow ([Forms](forms.md)), and their controls are its fields.
   - **A request arrives.** Choose a method (GET, POST, PUT or DELETE), a path and the request's fields.
   - **A message.** Another flow sent it with a Send node.
   - **A schedule.** Every hour (on the hour), day (at midnight) or week (as Monday begins), in UTC. `serve` runs it once each time. If the site
     was stopped, the flow runs once when it starts again.
3. Set Who may ask: anyone, signed-in people, or a role ([Sign-in](sign-in.md)).

## The node library

Press Insert (or `/`) in the block or node view to open the library, a list you can search by typing. It holds:

| Group | Nodes |
|---|---|
| Data | Validate (check the request's fields), Store (save a row), Update (change a row), Delete (remove a row, and what refers to it if you say so), Get (read one row), List (read rows, at most a number you set), Value (a fixed value or a request field), Total (how many rows there are, or a number field added up), Text (words with values in them, such as `{late} answers are late`: each name in braces is an input) |
| Logic | If (compare two values), For each (go through a list) |
| Respond | Answer with a page, a redirect or JSON |
| Notify | Tell the site's owner, with a subject |
| Services | Send a message to a flow in another service |
| Sealing | Encrypt what a form sends so only you can read it. Agents and `webcraft-cli apply` can add one; it isn't in the library yet. [Keys](serving.md#sealing-what-visitors-send) |

Each node has inputs. Fill each from the request, from a node that ran before, or from a value you type. Only what fits is offered.
An input that nothing fills says "empty" (required) or "not set".

## The block view

Blocks stack from top to bottom. A C-shaped block, such as If, holds its branches inside it. Choose Blocks above the flow, or press
Ctrl+1.

| Keys | What they do |
|---|---|
| Up, Down | Move through the blocks, and into and out of branches |
| Right, Left | Go into a block's slots, and come back |
| Enter | On a block: pick it, so the inspector shows it. On a slot: list what can fill it |
| Insert or `/` | Place a block after this one |
| Delete | Lift the block out |
| Home, End | First and last |

## The node view

Nodes are boxes joined by wires. Choose Nodes, or press Ctrl+2.

| Keys | What they do |
|---|---|
| Down, Up | Along the flow, and back |
| Left, Right | To a node that feeds this one, or one that reads it |
| Tab, Shift+Tab | Through the node's sockets and exits |
| Enter | On a node: pick it. On an input: list what fits. On an exit: list where it may go |
| Insert or `/`, Delete | Place a node, lift one |
| PageDown, PageUp | Visit every node in reading order |
| Home, End | First and last |
| Ctrl and `=` or `-` | Zoom between 50% and 200%. F fits the whole flow |

Both views change the same flow, and every change can be undone.

## Services

To split a site, choose Services in the list, then Add a service. Move a collection or flow into it from its inspector. Services talk
by messages: a Send node in one, a flow with a message trigger in another. `serve` runs them in one process, or each by itself
([serving.md](serving.md)), and Export writes a folder for containers ([Exporting](exporting.md)).

## Not yet

- Components, your own nodes as sandboxed WebAssembly, can be listed but don't run yet ([`docs/alpha.md`](../alpha.md)).
- No payment or date-comparison nodes ([gaps 22 and 23](../dogfood/quiet-ledger.md)).
- A flow can't answer with a page that holds values from the flow ([gap 20](../dogfood/quiet-ledger.md)).
