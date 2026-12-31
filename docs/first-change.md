# Your first change to WebCraft

This page takes you from "I want to help" to a change that is in WebCraft. You do not need AI for any step.

WebCraft is alpha software. AI agents write most of its code, and one person, Nova, decides what goes in. We want more people who try it, read it and change it.

## 1. Choose a task

- Look at the open issues with the label [`good first issue`](https://github.com/n3xu5-art/webcraft/labels/good%20first%20issue) or [`help wanted`](https://github.com/n3xu5-art/webcraft/labels/help%20wanted). Issues with the label `no code` need no programming.
- Write "I take this" in a comment on the issue. Then two people do not do the same work.
- If nothing occurs for 24 hours after such a comment, a different person can take the task. If you need more time, write one line. If you stop, say so. That is not a problem.
- For a small and clear error, open a pull request immediately. For a larger idea, open an issue with the **Proposal** form first.

## 2. Tasks that need no code

**A test on a device, or an hour of use:** you need only a [download](https://github.com/n3xu5-art/webcraft/releases). Write your report as a comment on the issue.

**A text, a translation or a sample site:** you can do all of the work on the GitHub website.

1. Open the file on GitHub and choose the pencil, or open the correct folder and choose **Add file**. GitHub makes your own copy of the project, a "fork".
2. Change the text, or upload the file that you saved in WebCraft.
3. Choose **Propose changes**, then **Create pull request**. Continue at step 4 of this page.

## 3. Tasks with code

1. On GitHub, choose **Fork** on the [WebCraft page](https://github.com/n3xu5-art/webcraft). You cannot send a branch to the project itself, but you can send it to your fork.
2. Get your fork, and make a branch:

   ```sh
   git clone https://github.com/YOUR-NAME/webcraft
   cd webcraft
   git switch -c my-change
   ```

3. Prepare your computer, build WebCraft, make the change and test it: [`develop.md`](develop.md), parts 1 to 4. [`code.md`](code.md) tells what each part of the code does.
4. Change only what the issue asks for. If you find a different fault, open an issue for it.
5. Send the branch to your fork: `git push -u origin my-change`. Git shows an address. Open it in your browser.

The full check, `cargo xtask ci`, took 18 minutes and 35 GB of disk on a computer with 4 processor cores. You can skip it, because GitHub runs it for you. In that case, say so in your pull request. The issue names the small test that is sufficient while you work.

**Your name:** each Git commit shows a name and an email address to all people, permanently. A handle is sufficient, and we do not need your legal name. GitHub can hide your address: Settings, Emails, **Keep my email addresses private**.

## 4. Open the pull request

1. The title says what changes for a person who uses WebCraft.
2. The text has the number of the issue: `Closes #123`.
3. A check reads two lines. If you do not know what to write, use these:

   ```
   Cycle: upkeep
   Deploy review: nothing to weigh
   ```

4. Say what you checked, and what you did not check. "I did not run the full check" is a good answer.
5. If an AI tool helped, say with which part. Read all of its work before you send it. You are responsible for the change, and you answer the questions about it.

## 5. What occurs after that

1. **A maintainer starts the checks.** For your first pull request, GitHub waits for a maintainer before it runs them. Until then it says that a workflow waits for approval. You did nothing incorrect.
2. **The checks run,** usually for about 10 minutes. If one is red, open it and read the last lines. If the cause is not clear, ask in the pull request.
3. **We read your change** and can ask questions. An agent of the project usually reads it first. If you hear nothing for 3 days, write a comment. That is our fault and not yours.
4. **A maintainer merges it.** All your commits become one commit with your name on it.
5. **It is in the next nightly build,** usually on the next day.

Your work gets the license of WebCraft: MIT or Apache-2.0.

## If you cannot continue

Write in the issue where you are and what you see. A question that this page does not answer is a fault in this page, and we want to correct it.

For a security problem, do not open an issue. [`SECURITY.md`](../SECURITY.md) says how to tell us in private.
