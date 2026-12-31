# Escrow with test coins

The marketplace in [`samples/market`](../../samples/README.md) holds the money of a buyer in a shared wallet. Three people have a part of the
wallet: the buyer, the seller and a mediator. Two of the three must agree to pay the money out.

**This is for test coins, which have no value. Do not use it for a real shop.** The developers of Monero say that shared wallets are
experimental. [`docs/design.md`](../design.md) §41 lists the ways that money can become stuck in one, so that you cannot get it out.

The marketplace never has a key. Each person makes their part of the wallet on their own computer. Each person also carries messages to and
from the page of the order. You can do this in two ways:

- with the helper on this page
- by hand, with the command-line wallet of Monero. The page "What to type, and what to keep" on the site explains this.

**A marketplace can lie on that page.** So take the commands from this guide, and not from a page or a message.

## Before you start

You need:

- **The programs of Monero.** The helper starts `monero-wallet-rpc`, which is in the same download as the command-line wallet. Get it from the
  site of Monero, and check its signature as that site explains. We tried the helper with version 0.18.3.1.
- **GnuPG.** Most Linux systems have it. The helper uses it to make a key for each order, and never looks at your own keys. If one of the three
  people does not have GnuPG, all three start with `--by-hand` (see below).
- **A node on the test network with the name stagenet.** Your own node is best: `monerod --stagenet`. You can also use the node of another
  person: add `--node ADDRESS:PORT` to `escrow start`. That person then learns your address, and when you look.
- **Your usual test wallet,** made with `monero-wallet-cli --stagenet`. It pays, and it receives payments. If you sell or mediate, it also signs.
  The helper never uses it.

## Make the wallet of the order

Each of the three people does this, each in their own folder. Use a new folder for each order.

1. Run `webcraft-cli escrow start my-order`. It makes the folder, and writes a key in `my-order/to-leave.txt`.
2. Paste the key on the page of the order, where the page asks for keys.
3. Wait until the page shows the keys of the other two. Then copy the page into a file, `page.txt`. You can copy the whole page.
4. Run `webcraft-cli escrow next my-order page.txt`, and paste what it writes on the page. This is your first message. It is sealed, so the
   person who runs the marketplace cannot read what the wallet will hold.
5. When the page shows the new messages of the other two, copy the page into `page.txt` again, and run the command in step 4 again. This
   occurs three more times. After the last step, the
   helper opens a copy of the finished wallet, and shows the address of the order.
6. If you are the seller or the mediator, sign the file `my-order/to-sign.txt` with your usual wallet. The helper shows the command. The file has
   the address, and a code that stands for the three keys.
7. All three of you leave the address and the proof on the page. The seller and the mediator also leave their signatures.

**The helper shows no address before the wallet is finished.** A wallet that is not finished also has an address, and money that you send there
is lost.

If a message is wrong, or comes from another step, nothing changes. Get the correct message, and type the same command again.

**If one of you uses the command-line wallet of Monero by hand,** all of you must leave out the keys. Start with
`webcraft-cli escrow start my-order --by-hand`. Then the person who runs the marketplace can read what the wallet holds, but still cannot take it.

**Keep the whole folder until the order is complete, and put a copy of it in another place.** It has your key and its password. A person who
takes the folder has one key of the three. One key cannot pay anybody, but do not leave the folder where other people can get it. If two of the
three folders are lost, the money is lost, and nobody can help.

## Pay in

### If you are the buyer

1. Get the usual address of the seller and of the mediator from a place that is not the marketplace.
2. Check the two signatures before you pay:

   ```
   webcraft-cli escrow check my-order --signer THEIR-USUAL-ADDRESS --signature SIGNATURE
   ```

   It says no if the wallet of a person signed something else. It also says no if somebody changed a key on the way. Then do not pay.
3. Run `webcraft-cli escrow show my-order`. It shows the address in **your own folder**.
4. Pay the whole price in one payment to that address, from your usual test wallet.

### If you are the seller

Run `webcraft-cli escrow show my-order`. It says what came in, if it is possible to pay it out now, and if somebody locked it. Do not send
the goods before it says that all of the money can be paid out.

## Pay out

Two of the three do this: the buyer and the seller, or the mediator and the person who is right.

1. Both run `webcraft-cli escrow export my-order`, and paste what it writes on the page.
2. The first person makes the payment from a copy of the page: `webcraft-cli escrow pay my-order page.txt --to ADDRESS`. Then this person
   pastes what it writes on the page.
3. The second person looks at the payment: `webcraft-cli escrow sign my-order page.txt`. It says how much goes to whom, and signs nothing.
4. If that is what you agreed, the second person types the command again with `--to` and the address. Get the address from the person, and not
   from the marketplace. The helper signs and sends the payment only if all of the money in the wallet goes there, less the fee of the network.

To divide the money, give the same two addresses and shares in step 2 and in step 4: `--to ADDRESS=60 --to ADDRESS=40`. The helper then keeps back one part in 200 for the fee of
the network. What remains of that part stays in the wallet of the order.

If a wallet says that something is stale, both run `webcraft-cli escrow export my-order --again`, and start again at step 1. Keep only the
newest texts in `page.txt`.

The helper tells the person who signed last that the payment went out. **The other two folders do not learn this,** and continue to show the
money. The person who receives the money looks in their usual wallet.

If the buyer says nothing for 21 days after the seller sent the goods, a mediator signs with the seller. Then the seller gets the money. The
marketplace reminds the buyer on the buyer's own page after 7 days and after 14 days.

## If something goes wrong

| What occurred | What to do |
|---|---|
| The marketplace is gone | Send the same texts to each other in another way. The site has nothing that you do not have |
| One of the three people is gone | The other two pay the money out |
| Your computer is gone | Use the copy of the folder |
| The program does not answer | Look in `work/wallet.log` in the folder. It has addresses, so do not post it where people can read it |
