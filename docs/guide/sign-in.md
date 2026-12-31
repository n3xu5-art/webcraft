# Sign-in and roles

This page shows how people can sign in to your site, and how to give them roles. It also shows how to choose who can see a page or run a flow. For the
server, such as client ids and people, see [Running a site with `serve`](serving.md).

## What you need

- A site that is open in WebCraft, with the Backend area open (View › Backend).
- To try it on a running site: `webcraft-cli serve`. For a provider such as Google, you also need an account with that provider.

## Add a way to sign in

1. In the Backend list, choose Sign-in, press Insert, and choose A way to sign in. The quickest one to start with is Sign in with n3xu5.
2. Select the provider. In the inspector, you can change:
   - **Kind:** n3xu5, Google, GitHub, Another OpenID provider, or Accounts on this site (name and password).
   - **Label:** the words on the sign-in button.
   - **Issuer:** the address of the provider. This is only for another OpenID provider. The inspector says if you can use the address.
   - **Who may make an account:** this is only for accounts on this site. See below.
3. Read the names of the two variables in the inspector: `WEBCRAFT_AUTH_<ID>_CLIENT_ID` and `WEBCRAFT_AUTH_<ID>_SECRET`. The person who
   runs the site sets them on the server. They are never in the site file, and never in WebCraft.

<!-- screenshot: the Backend list with a Sign-in group and a provider's inspector -->

You can choose GitHub in the editor. But `webcraft-cli serve` does not start with it, because that part is not built yet.

## Accounts that the site keeps

Choose Accounts on this site. People make a name and a password, with no email. If a person loses both the password and the recovery code, they
cannot get the account back. The inspector says so. A site can have only one of these. Choose who can make an account:

- **Only people I give a code to.** You make a code for one name. Only that name can use it.
- **Anyone with an invite code.** Each invite works one time, for any name.
- **Anyone.** No code is necessary.

You make the codes with `webcraft-cli people` ([Running a site with `serve`](serving.md)).

## Sign-in and sign-up on a page of your site

A site that has a sign-in provider has a plain sign-in page at `/_webcraft/auth/sign-in`. You can also put sign-in on a page of your own design.

1. Open a page that anyone can see. Press Insert, and choose Widget.
2. Choose **Sign in**. It shows the form for the accounts on this site, and one link for each other provider.
3. If the site keeps accounts, choose **Make an account** too. It makes an account. Then it shows the recovery code one time.

More widgets are for a person who has an account:

- **Get an account back** sets a new password with the recovery code. Then it shows a new code.
- **Change a password** asks for the password now and for the new one. It signs the person out in all other places, and it shows a new
  recovery code. The old code stops.
- **A new recovery code** asks for the password. Then it shows a new code, and the old code stops.
- **Where you are signed in** lists each place where the person is signed in. It shows the day it started and the day of its last use. A
  button signs the person out there. The site does not know which device a place is.

Put the last three on a page for signed-in people, for example "Your account". The **Sign in** widget shows links to them when a person
is signed in. If you do not put these widgets on a page, the site has plain pages for them.

When a person must sign in to see a page, the site sends the person to your page. After sign-in, the person goes back to the page that
they asked for.

The server draws these parts. They work with no script. You can change the space, the colours and the position. You cannot change the
fields or the words. The Properties panel shows what each part protects and what it does not protect.

WebCraft refuses these designs:

- two parts of the same type on one page
- a part in a repeat, or in a box that opens and closes, or on a page that shows one row
- **Sign in**, **Make an account** or **Get an account back** on a page that is only for signed-in people
- a part on a page that holds code, because the code can read the password.

A person who controls the server can read a password when a person types it. These parts do not prevent that.

## Roles

A role is a name that some signed-in people have, such as `editor`.

1. In the list, choose Roles, press Insert, and choose A role. Type its name.
2. To rename a role, press F2. To remove it, press Delete. The inspector lists the pages and flows that use it.
3. To give a person a role, use `webcraft-cli people grant`. Or start a site with `serve --owner`, which gives that person all roles.

A site can keep two roles apart, for example the person who runs a market and the person who settles its disputes. To do this, use
`rolesApart` in the site file. Then nobody can have both roles, and `--owner` does not give the owner the one that is kept from them.

## Who can see a page, and who can ask for a flow

- **A page:** open the page, and find Who may see this page in Properties. Choose Anyone, Signed-in people, or a role. The Pages list then
  says "members only", or "for" and the role.
- **A flow:** select the flow in Backend, and find Who may ask. The choices are the same.

Both are grey until the site has a way to sign in. No person asks for a flow that a schedule or a message starts. So that flow does not
have this choice.

## The Sign out button

Insert › Forms › Sign out button adds a button that signs the person out. It is grey until the site has a way to sign in. If a site with
no way to sign in has this button, Problems shows a warning.

## Not possible yet

- You cannot try a members page with a pretend sign-in while you design ([gap 15](../dogfood/quiet-ledger.md)). You need a real provider,
  or accounts that the site keeps.
- GitHub sign-in does not work on a running site.
- A site cannot open a person's n3xu5 files. Sign-in with n3xu5 gives the site a person, not their files
  ([gap 28](../dogfood/quiet-ledger.md)).
