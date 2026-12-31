# Sealing what visitors send

Some forms take things that nobody must be able to read on the server: a tip, a question about health, an application for a job. A flow with a Seal node encrypts them
to your OpenPGP key before the server stores anything. `serve` never has the key that opens them, and WebCraft has no way to open them.

**What it protects:** a person who copies the disk or a backup, or who breaks in later, cannot read what visitors sent.

**What it does not protect:**

- A person who controls the server while a message arrives can read that message.
- It does not hide that a person sent something, or which keys open it.
- It is not post-quantum yet (see the end of this page).

## Seal a form

1. In the editor, select the form.
2. In Properties, choose **Seal what this form sends**. The settings of the flow have the same button.

The flow then seals all that the form sends when it arrives. It stores only the sealed text. The notice of the flow also has only the sealed text. The button gives
the list of keys the name `tips`. You can change this name in the settings of the Seal node.

**Tell your visitors.** Insert has two widgets for the page of the form:

- **This form is sealed** says what the lock protects, how many keys open what a person sends, and until when. If no key can be used, it says that the form is closed.
- **This form is sealed, with its keys** also shows the fingerprint of each key. Think before you use this one: with a fingerprint, a person can frequently find a name
  and an address on a key server.

If a form of the page sends something that is not sealed, WebCraft does not publish a page with one of these widgets.

## Make the keys

You need [GnuPG](https://gnupg.org) on a computer that is **not** the server. A computer that is never online is best.

1. Make a key. GnuPG asks for a passphrase. Choose a long one, and do not lose it.

   ```bash
   gpg --quick-generate-key "Tips 2027" default default 2y
   ```

2. Make a spare key in the same way, with a different name. Keep it in a different place. **If you lose all keys, all that is sealed is lost.**

   ```bash
   gpg --quick-generate-key "Tips 2027 spare" default default 2y
   ```

3. Write the two public keys to one file. You can safely copy this file to any place.

   ```bash
   gpg --armor --export "Tips 2027" "Tips 2027 spare" > tips.pub.asc
   ```

   Never copy the secret keys to the server. If `serve` finds one, it does not start.
4. Check the file, on the server or on any computer with WebCraft. For each key, the command says if you can use it, and until when. `serve` makes the same checks
   when it starts.

   ```bash
   webcraft-cli seal check tips.pub.asc
   ```

   The command exits with 0 only if you can use all keys. `--json` prints each key as the status does.
5. Put the file in the data folder of the site, as `seal/tips.pub.asc`. `tips` is the name in the Seal node.
6. Start the site. The log says which keys can open what visitors send. Compare them with what `gpg --fingerprint` prints.
7. **Before you tell anyone about the form, send a message to yourself, and open it.** Copy the sealed text to the computer with the key:

   ```bash
   gpg --decrypt message.asc
   ```

   A long line continues on the next line, after `  \ `. Each line that a sender writes starts with four spaces, or with `  \ ` if it continues the line before. So a name at the very left, such as `message:`, always comes from the
   form itself. Use a window with at least 80 columns.

**When a key ends, or you revoke it,** put a new file in the same place. `serve` uses it within a minute. The log tells you a month before a key ends. **If no key works, the
server refuses the form, and says that it saved nothing.** It never stores a message that is not sealed.

## Open the messages

On a page for people with a role, a sealed field has the link "Sealed message (.asc)". It saves the message as `<field>-<id>.asc`. Copy the files to the computer with the key,
and open each one with `gpg --decrypt`.

### Pictures

The server also seals the pictures that a form sends. Each picture is a separate file. The link "Sealed picture (.gpg)" saves it as `<field>-<id>.gpg`. To open it on the computer with the key:

```bash
gpg --output photo.jpg --decrypt photo-0123456789abcdef0123456789abcdef.gpg
```

- The file is a JPEG or a PNG. Most programs open it with one of these names.
- The server removes the location, the time and the camera data before it seals a picture.
- The operator of the server can see that a picture arrived, the approximate time and the approximate size. The operator cannot open the picture.
- The server has the picture in memory for a moment when it arrives. A person who controls the server at that moment can see it.
- The seal does not show who sent a picture, or that a picture and a message belong together. A person who controls the server can move a picture to a different message.
- WebCraft Offline does not open pictures yet. If you made your keys with it, use `gpg --import` with the file of the secret key on the offline computer.
- Each person who has your public key can seal a file to it. The file can be dangerous. Open pictures on a computer that has no other use.

### With WebCraft Offline

You can carry the messages to an offline computer in one file, a parcel.

1. On the server, put the newest tips in a parcel:

   ```bash
   webcraft-cli parcel make site.webcraft --data ./webcraft-data --need open-tips=tips:tips.tip tips.parcel
   ```

   `tips` before the colon is the list of keys from the Seal node. `tips.tip` is the collection and its sealed field.
2. If there are more tips than one parcel can hold, the command says how many. It also shows the command for the next ones, which ends in `:before=` and the id of the oldest tip.
3. Carry `tips.parcel` to the offline computer on a USB stick, and open it in WebCraft Offline.
4. Choose **Start: read the tips of tips**. Unlock the key that you use, or the spare key, and read the tips one at a time.
5. To keep a tip, choose **Save this tip as a file**. This saves plain text in a folder that you choose, and never in the parcel.
6. At the end, choose if the parcel carries back which tips you marked as read. It carries only their numbers, and nothing that they said.
7. On the server, run `webcraft-cli parcel take tips.parcel --data ./webcraft-data`. It says which tips you marked.
8. Erase the USB stick before it goes to the offline computer again.

Only sealed values go into the parcel, and only those for the keys in `seal/tips.pub.asc`. A parcel has the newest 256 at most. "Newest" is by the time when the server stored them. If people sent two
tips at almost the same time, the order of these two can be different.

Each person with your public keys can seal a message. So a tip is the words of a person, and not of the server.

## Make the server safer

**If a reverse proxy is in front of the server:** the proxy gets each message and picture before the server seals it. Many proxies write a large request to a temporary file on the
disk. That file is not sealed, and a person can find it again after the proxy deletes it. nginx does this by default. To stop it, put these lines in the `location` of the site:

```nginx
proxy_http_version 1.1;
proxy_request_buffering off;
```

- For a different proxy, find the setting for request buffering in its manual.
- Do not use a proxy service of another company (a CDN) for this form. That company can read what the visitor sends.
- The onion profile uses no reverse proxy.

**Encrypt the swap space of the server, and stop crash dumps.** Each message and picture is in memory, not sealed, for a moment. The system can copy that memory to the disk.

**Start with a new data folder** if the old one held messages from before you sealed them. The old folder still has them.

## Not post-quantum yet

Today, nobody can open the sealed text without the secret key. But a person can keep a copy of the sealed text. If a large quantum computer exists one day, that person could open the copy.

There is no post-quantum key yet that GnuPG and the other OpenPGP programs all open. So WebCraft accepts the keys of today, and says so: in the log when it starts, and as
`post_quantum: false` in the status. When this changes, this page will say which key to make. Until then, use keys that end after two years, as above. This limits how much one key protects.
