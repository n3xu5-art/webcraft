# Dogfood: The Quiet Ledger (2026-12-10)

A fictional site, built in WebCraft's editor on screen to find gaps. It doesn't name or describe any real person. "The Quiet Ledger"
is the work of a pseudonymous journalist, "Wren". It has a clearnet mirror and an onion mirror that carry the same content.

**What it needs:**
- a blog;
- a tipline;
- a merch shop paid in cryptocurrency, with escrow and reviews;
- storage and web apps for working on stories, through n3xu5;
- a canary;
- a dead-man switch.

The aim is a site simple enough to build and deploy (for pretend) quickly, and complex enough to find what's missing.

## Plan

| Part | How WebCraft would do it |
|---|---|
| Blog | Pages, and posts as a collection |
| Tipline | A form, then a flow, into a `tips` service |
| Shop | Products, orders and reviews; escrow states |
| Workspace | Sign in with n3xu5 on the clearnet mirror, local accounts on the onion mirror; links to n3xu5's apps |
| Canary and mirrors | WC-25c |
| Dead-man switch | A check-in flow and a schedule |
| Mirrors | One design, the clearnet profile and the onion profile |

## Gaps found

Each gap gets a severity: **blocks** (the site can't do it), **works around** (it can, awkwardly) or **papercut**.

