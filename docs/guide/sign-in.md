# Sign-in and roles

This page shows how to let people sign in to your site, give some of them roles, and choose who may see a page or run a flow. The
server side, such as client ids and people, is in [Running a site with `serve`](serving.md).

## What you need

- A site open in WebCraft, with the Backend area open (View › Backend).
- To try it for real, `webcraft-cli serve`, and for a provider such as Google, an account with that provider.

## Add a way to sign in

1. In the Backend list, choose Sign-in, press Insert, and choose A way to sign in. Pick Sign in with n3xu5 for the quickest start.
2. Pick the provider. In the inspector you can change:
   - **Kind.** n3xu5, Google, GitHub, Another OpenID provider, or Accounts on this site (name and password).
   - **Label.** The words on the sign-in button.
   - **Issuer.** For another OpenID provider only: the provider's address. The inspector says whether the address can be used.
   - **Who may make an account.** For accounts on this site only. See below.
3. The inspector also names two variables, `WEBCRAFT_AUTH_<ID>_CLIENT_ID` and `WEBCRAFT_AUTH_<ID>_SECRET`. Whoever runs the site sets
   them where it is served. They are never in the site file, and never in WebCraft.

<!-- screenshot: the Backend list with a Sign-in group and a provider's inspector -->

Choosing GitHub works in the editor, but `webcraft-cli serve` refuses to start with it until it is built.

## Accounts kept by the site

Choose Accounts on this site. People make a name and a password, with no email. A person who loses both their password and their
recovery code can't get the account back, and the inspector says so. A site has one of these at most. Who may make an account:

- **Only people I give a code to.** You make a code for one name, and only that name can use it.
- **Anyone with an invite code.** Each invite works once for any name.
- **Anyone.** No code.

You make the codes with `webcraft-cli people` ([serving.md](serving.md)).

## Sign-in and sign-up on a page of your site

A site that has a sign-in provider has a plain sign-in page at `/_webcraft/auth/sign-in`. You can put sign-in on a page of your own design as an alternative.

1. Open a page that anyone may see. Press Insert and choose Widget.
2. Choose **Sign in**. It shows the form for the accounts on this site, and one link for each other provider.
3. Choose **Make an account** if the site keeps accounts. It makes an account. Then it shows the recovery code one time.

More widgets are for a person who has an account:

- **Get an account back** sets a new password with the recovery code. Then it shows a new code.
- **Change a password** asks for the password now and for the new one. It signs the person out in all other places, and it shows a new recovery code. The old code stops.
- **A new recovery code** asks for the password. Then it shows a new code, and the old code stops.

- **Where you are signed in** lists each place where the person is signed in, with the day it started and the day of its last use. A button signs the person out there. The site does not know which device a place is.

Put the last three on a page for signed-in people, for example "Your account". The **Sign in** widget shows links to them when a person is signed in. If you do not put these widgets on a page, the site has plain pages for them.

When a person must sign in to see a page, the site sends the person to your page. After sign-in, the person goes back to the page that they asked for.

The server draws these parts. They work with no script. You can change the space, the colours and the position. You cannot change the fields or the words. The Properties
panel shows what each part protects and what it does not protect.

WebCraft refuses these designs:

- two parts of the same type on one page;
- a part in a repeat or in a box that opens and closes, or on a page that shows one row;
- **Sign in**, **Make an account** or **Get an account back** on a page that is only for signed-in people;
- a part on a page that holds code, because the code can read the password.

A person who controls the server can read a password when a person types it. These parts do not prevent that.

## Roles

A role is a name that some signed-in people have, such as `editor`.

1. In the list, choose Roles, press Insert, and choose A role. Type its name.
2. F2 renames a role. Delete removes it. The inspector lists the pages and flows that use it.
3. Give a person a role with `webcraft-cli people grant`, or start a site with `serve --owner`, which gives that person every role. A site can keep two roles apart, such as whoever runs a market and whoever settles its disputes: `rolesApart` in its file. Then nobody has both, and an owner isn't given the one that is kept from them.

## Who may see a page, who may ask a flow

- **A page.** With the page open, find Who may see this page in Properties. Choose Anyone, Signed-in people, or a role. The Pages list
  then says "members only" or "for" and the role.
- **A flow.** Pick the flow in Backend and find Who may ask. The choices are the same.

Both are greyed out until the site has a way to sign in. A flow started by a schedule or a message is not asked by anyone, so it has
no such choice.

## The Sign out button

Insert › Forms › Sign out button adds a button that signs the person out. It stays greyed out until the site has a way to sign in.
Problems warns about one on a site with none.

## Not yet

- A stand-in sign-in for trying a members page while you design ([gap 15](../dogfood/quiet-ledger.md)). You need a real provider, or
  accounts kept by the site.
- GitHub sign-in on a running site, as above.
- A site's link to someone's n3xu5 files. Signing in with n3xu5 gives the site a person, not their files
  ([gap 28](../dogfood/quiet-ledger.md)).
