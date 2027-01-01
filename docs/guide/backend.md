# The backend: collections, flows and services

This page shows how to keep data in collections, and how to build flows that run when something occurs. It also shows how to see a flow as
blocks or as nodes. `webcraft-cli serve` runs what you build ([Running a site with `serve`](serving.md)).

## What you need

You need a site that is open in WebCraft. Open the Backend area with View › Backend. To move between areas, press F6.

## The parts

- A **collection** holds rows. Each field has a name and a kind.
- A **flow** is a chain of nodes. It runs when its trigger starts it.
- A **service** is a part of the backend that has a name, and its own collections and flows. A small site has none. Then all of it is one
  service, and WebCraft does not speak of services.
- **Sign-in** and **roles** are in the same list. See [Sign-in and roles](sign-in.md).

The Backend area has the list on the left and an inspector on the right. The selected flow is in the middle, as blocks or as nodes.

<!-- screenshot: the Backend area with a flow shown as blocks -->

## Collections and fields

1. In the list, press the Insert key, and choose A collection. Type its name. A name starts with a letter from a to z. It can have a to z,
   0 to 9 and `_`, and 32 characters at most.
2. Select the collection, press Insert again, and choose A field.
3. Choose its kind: Text, Long text, Email, Address, Number, Yes or no, Date, Date and time, Choice, Reference (a row of another
   collection), List or Person.
4. Set the limits of the field in the inspector: longest, smallest, largest, whole numbers only, options (one on each line), Required. With
   Unique, two rows cannot have the same value, for example one contact for each email.

To rename the selected item in the list, press F2. A name starts with a letter from a to z, and no other item of that kind may already have it. When you rename a flow, each form that named it now names the new name. When you rename a node, the start of the flow, the exits and the wires that named it use the new name. To remove the selected item, press Delete. If something uses it, WebCraft refuses to remove it and says why.

## Flows and triggers

1. In the list, press Insert, and choose A flow.
2. Select the flow. In the inspector, choose its Trigger:
   - **A form is sent.** A form gives the name of the flow ([Forms](forms.md)). The controls of the form are the fields.
   - **A request arrives.** Choose a method (GET, POST, PUT or DELETE), a path, and the fields of the request.
   - **A message.** Another flow sends it with a Send node.
   - **A schedule.** Every hour (on the hour), day (at midnight) or week (as Monday begins), in UTC. `serve` runs it one time
     for each. If the site was stopped, the flow runs one time when the site starts again.
3. Set Who may ask: anyone, signed-in people, or a role ([Sign-in and roles](sign-in.md)).

## The node library

To open the library, press Insert or `/` in the block view or the node view. To search the list, type. It has:

| Group | Nodes |
|---|---|
| Data | Validate (check the fields of the request), Store (save a row), Update (change a row), Delete (remove a row, and also what refers to it if you say so), Get (read one row), List (read rows, up to a number that you set), Value (a fixed value or a field of the request), Total (the number of rows, or the sum of a number field), Text (words with values in them, such as `{late} answers are late`. Each name in braces is an input) |
| Logic | If (compare two values), For each (go through a list) |
| Respond | Answer (with a page, a redirect or JSON) |
| Notify | Tell the owner of the site, with a subject |
| Services | Send a message to a flow in another service |
| Sealing | Encrypt what a form sends, so that only you can read it. It is not in the library yet. Agents and `webcraft-cli apply` can add one. [Keys](sealing.md) |

Each node has inputs. An input can get its value from the request, from a node that ran before, or from what you type. WebCraft offers only what
fits. If an input has no value, it says "empty" (when it is required) or "not set".

## The block view

To see it, choose Blocks above the flow, or press Ctrl+1. The blocks go from top to bottom. A block with the shape of a C, such as If, has its
branches in it.

| Keys | What they do |
|---|---|
| Up, Down | Go through the blocks, and into and out of branches |
| Right, Left | Go into the slots of a block, and back |
| Enter | On a block: select it, and the inspector shows it. On a slot: list what can fill it |
| Insert or `/` | Put a block after this one |
| Delete | Remove the block |
| Home, End | Go to the first or the last block |

## The node view

To see it, choose Nodes, or press Ctrl+2. Nodes are boxes, and wires connect them.

| Keys | What they do |
|---|---|
| Down, Up | Go along the flow, and back |
| Left, Right | Go to a node that gives this one a value, or to one that reads it |
| Tab, Shift+Tab | Go through the sockets and exits of the node |
| Enter | On a node: select it. On an input: list what fits. On an exit: list where it can go |
| Insert or `/`, Delete | Put in a node, or remove one |
| PageDown, PageUp | Go to each node, in the order that you read them |
| Home, End | Go to the first or the last node |
| Ctrl and `=` or `-` | Zoom between 50% and 200% |
| F | Show the whole flow |

Both views change the same flow. You can undo each change.

## Services

1. To divide a site into services, choose Services in the list, and then Add a service.
2. To move a collection or a flow into the service, use the inspector of that collection or flow.

Services send messages to each other. One has a Send node, and the other has a flow with a message trigger. `serve` runs all of them in one
process, or each one alone ([Services](services.md)). Export writes a folder for containers ([Exporting](exporting.md)).

## Not possible yet

- Components are your own nodes, as WebAssembly in a sandbox. You can list them, but they do not run yet ([`docs/alpha.md`](../alpha.md)).
- There are no nodes for payments, or to compare dates ([gaps 22 and 23](../dogfood/quiet-ledger.md)).
- A flow can answer with a page that shows values from the flow. But you can only set this in the site file, not in the window.
