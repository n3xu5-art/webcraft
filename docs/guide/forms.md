# Forms

This page shows how to build a form, label its fields, and choose the flow that receives what people send.

## What you need

A site open in WebCraft. To do something with what people send, you also need a flow, which [the backend page](backend.md) explains.
You can make one from the form itself, as step 6 shows.

## Build a form

1. Pick where the form goes, then choose Insert › Forms › Form. The form starts with a Send button and nothing else.
2. With the form picked, add a Label (Insert › Forms › Label). A new label starts with a Field inside it, so the label names the field.
3. Pick the field. In Properties, set:
   - Type of field: Text, Email address, Web address, Phone number, Number, Date, Checkbox, Radio button, Picture or Hidden value.
   - Name it is sent as: the name the flow sees.
   - Required, Placeholder and, for the types that have them, a starting value, a date range or a number range.
4. For a longer answer, add a Text area (Insert › Forms › Text area). For a pick-one list, add a Choice list, then add Choices inside
   it (Insert › Forms › Choice). The words a reader sees are each choice's Text. A first choice with no value, such as "Choose one",
   means that nothing was chosen.
5. Keep the Send button. A form without one can't be sent without script, and Problems says so.
6. Pick the form. Under Sends to flow, choose a flow that a form starts, or choose A new flow…. WebCraft makes a flow with a form
   trigger, points the form at it, and shows it in Backend.

<!-- screenshot: a form picked, Properties showing Sends to flow -->

The form's Action (a path like `/contact`) is where it posts. Leave it empty and the form posts to the page it is on, and Problems
says so.

## Labels

Every field needs a name a screen reader can read. A placeholder doesn't count. Two ways to give one:

- Put the field inside a Label. This is what Insert › Label does.
- Or pick a Label that stands apart, and choose Points at the control with id, then give the field an id (under Id) to match.

## What a flow sees

The flow's trigger lists the form's controls as its fields. A Text field is text of up to 1,000 characters. A Number field carries its
smallest and largest if you set them. A Validate node in the flow can check them, and can say what a text must look like: what it begins
with, which characters it may hold, how short it may be and what must not be in it (`looks`, in the site's file for now).

## Pictures

A field of the type Picture lets people choose a picture from their device, or take one with a phone. To keep and show it:

1. In Backend, give the collection a field of the kind Picture. Its longer side in pixels is how large a picture is kept: 1600 fills any screen, and 800 is enough beside words.
2. In the form's flow, wire the field through the Validate and Store nodes like any other.
3. On a page that shows the rows, add an image and choose the picture under Shows, in Properties. Write its alt text with the row's words, such as `{title}: {photo_shows}`,
   and ask for those words in the form. Where a row has no picture, the image is left out.

JPEG, PNG and WebP are taken, up to 20 MiB. WebCraft keeps a new picture made from the pixels, so where and when a photo was taken isn't in it, and neither is anything hidden in the file. Only people
who may see the row can see its picture. Whoever runs the server can see it too, unless it is sealed. A form that changes a row leaves the picture as it is unless another is chosen. To take it away, make a flow that updates the field with an empty text.

### Pictures for certain people only

1. Select the form.
2. Choose **Seal what this form sends** in Properties. The server then locks each picture to your keys before it saves the picture.
3. On the page for the people who have a key, add a value of the row. The page shows it as a link to the locked file. An image cannot show it.
4. Tell your visitors what this protects: put **This form is sealed** on the page. A person who controls the server when a picture arrives can see that picture. After that, no person can open it without a key.

To make the keys and open the files, refer to [Sealing](serving.md#sealing-what-visitors-send).

## Not yet

- A number field can't say "whole numbers" in the form itself. Use a Validate node ([gap 12](../dogfood/quiet-ledger.md)).
- Answers are stored as plain text unless the form's flow seals them. To seal them, select the form and choose **Seal what this form
  sends** in Properties (the flow's settings have the same button). It is one step, and Ctrl+Z takes it back
  ([Sealing](serving.md#sealing-what-visitors-send)).
