# Escrow with test coins

The marketplace in [`samples/market`](../../samples/README.md) holds a buyer's money in a wallet that takes two of three people: the buyer, the seller and a mediator. **It is for test
coins, which are worth nothing.** Monero's own developers call shared wallets experimental, and [`docs/design.md`](../design.md) §41 lists the ways money gets stuck in one. Don't use it for a real shop.

The marketplace never has a key. Each person makes their part of the wallet on their own machine, and carries messages to and from the order's page. There are two ways: the helper below, or
Monero's command-line wallet by hand, which the page "What to type, and what to keep" on the site explains.

**A marketplace could lie on that page.** So take the commands from here, whatever a page or a message says.

## Before you begin

- **Monero's own programs.** The helper starts `monero-wallet-rpc`, which comes in the same download as Monero's command-line wallet. Get it from Monero's site and check its signature as
  they explain there. The helper was tried with version 0.18.3.1.
- **GnuPG,** which most Linux systems have. The helper makes a key for each order with it, and never looks at your own. Without it, all three of you start with `--by-hand` (below).
- **A node on the test network called stagenet.** Your own is best: `monerod --stagenet`. Another person's works too (`--node ADDRESS:PORT` with `escrow start`), and learns your
  address and when you look.
- **Your usual test wallet,** made with `monero-wallet-cli --stagenet`. It pays, it is paid, and if you sell or mediate it signs. The helper never touches it.

## Make the order's wallet

Each of the three does this in a folder of their own. Take a new folder for each order.

1. `webcraft-cli escrow start my-order` makes the folder and writes a key, in `my-order/to-leave.txt`. Paste it on the order's page, where it asks for keys.
2. When the page shows the other two's keys, copy the page into a file, `page.txt`. The whole page will do. Then `webcraft-cli escrow next my-order page.txt`, and paste what it writes. This
   is your first message, sealed so that whoever runs the marketplace can't read what the wallet will hold.
3. Do the same each time the page shows the other two's messages, three times more. After the last step it opens a copy of the finished wallet and shows the order's address. Until then it shows none: a wallet that isn't finished shows an
   address too, and money sent there is gone.
4. Sellers and mediators sign the file `my-order/to-sign.txt` with their usual wallet, as it says. It holds the address and a code that stands for the three keys. All three leave the address and the proof on the page.

A message that is wrong or from another step changes nothing: get the right one and type the same again.

If one of you types into Monero's command-line wallet, all of you leave the keys out: start with `webcraft-cli escrow start my-order --by-hand`. Whoever runs the marketplace can then read what the
wallet holds, and still can't take it.

**Keep the whole folder until the order is done, and put a copy of it somewhere else.** It holds your key and its password. Whoever takes it has one key of the three, which pays nobody, but don't
leave it lying about. If two of the three folders are lost, the money is gone and nobody can help.

## Pay in

The buyer checks the two signatures before paying, with the usual address of each from somewhere that isn't the marketplace:

```
webcraft-cli escrow check my-order --signer THEIR-USUAL-ADDRESS --signature SIGNATURE
```

It says no when someone's wallet signed something else, and also when a key was changed on the way. Don't pay then.

Then pay the whole price at once from your usual test wallet, to the address that **your own folder** shows (`webcraft-cli escrow show my-order`).

The seller types `webcraft-cli escrow show my-order` too. It says what came in, whether it can be paid out yet, and if someone locked it. Send nothing before it says that all of it can be paid out.

## Pay out

Two of the three do this: the buyer and the seller, or the mediator and the one who is right.

1. Both type `webcraft-cli escrow export my-order`, and paste what it writes on the page.
2. One makes the payment, from a copy of the page: `webcraft-cli escrow pay my-order page.txt --to ADDRESS`. To share it, give two: `--to ADDRESS=60 --to ADDRESS=40`. A two-hundredth is held back
   then for the network's fee, and what is left of that stays in the order's wallet. Paste what it writes.
3. The other looks at it: `webcraft-cli escrow sign my-order page.txt`. It says how much goes to whom, and signs nothing.
4. If that is what you agreed on, type it again with `--to` and the address, which you have from the person and not from the marketplace. It signs and sends the payment only if everything in the
   wallet goes there, less the network's fee.

If a wallet says that something is stale, both type `webcraft-cli escrow export my-order --again` and begin at the first step. Leave only the newest texts in `page.txt`.

The one who signed last is told that it was sent. **The other two folders don't learn that:** they go on showing the money. Whoever was paid looks in their usual wallet.

If the buyer says nothing for 21 days after the thing was sent, a mediator signs with the seller, and the seller has the money. The marketplace reminds the buyer on their own page after 7 days and
after 14.

## If something goes wrong

| What happened | What to do |
|---|---|
| The marketplace is gone | Pass the same texts in any other way. Nothing is on the site that you don't have |
| One of the three is gone | The other two pay it out |
| Your machine is gone | Use the copy of the folder |
| The program doesn't answer | Look in the folder's `work/wallet.log`. It holds addresses, so don't post it where people can read it |
