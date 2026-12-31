# Forms

On this page, you learn to build a form, give its fields names, and select the flow that gets what people send.

You need a site that is open in WebCraft. A *flow* does something with what people send. [The backend](backend.md) describes flows. You can also make
one from the form, in step 6.

## Build a form

1. Select the place for the form, then Insert › Forms › Form. The form has only a Send button.
2. With the form selected, add a Label (Insert › Forms › Label). A new label has a Field in it, so the label is the name of the field.
3. Select the field. In Properties, set these:
   - **Type of field:** Text, Email address, Web address, Phone number, Number, Date, Checkbox, Radio button, Picture or Hidden value.
   - **Name it is sent as:** the name that the flow sees.
   - **Required** and **Placeholder**. Some types also have a first value, or the smallest and the largest date or number.
4. Add the other fields:
   - For a long answer, add a Text area (Insert › Forms › Text area).
   - For one answer from a list, add a Choice list. Then add Choices in it (Insert › Forms › Choice). The Text of each choice is what a reader
     sees. If the first choice has no value, such as "Choose one", it means that the person selected nothing.
5. Keep the Send button. Without it, a person cannot send the form when scripts are off. Problems tells you.
6. Select the form. Below Sends to flow, select a flow that a form starts, or A new flow…. For a new flow, WebCraft makes the trigger, connects the
   form to it, and shows it in Backend.

The Action of the form is the address that gets the answers, for example `/contact`. If it is empty, the form sends them to its own page, and Problems tells
you.

## Labels

Each field needs a name that a screen reader can read. A placeholder is not sufficient. There are two ways:

- Put the field in a Label. Insert › Label does this.
- If the Label is in a different place, select it, and use "Points at the control with id". Then give the field the same id, below Id.

## What the flow gets

The trigger of the flow has the fields of the form. A Text field has 1,000 characters at most. A Number field has the smallest and the largest
number that you set.

A Validate node in the flow can check the values. It can also say how a text must look, for example how it starts, which characters
it can have, and how short it can be. You set this in the site file (`looks`), not in the window yet.

## Pictures

With a field of the type Picture, a person selects a picture on their device, or takes one with a phone. To keep it and show it:

1. In Backend, give the collection a field of the kind Picture. "Its longer side in pixels" is the size that WebCraft keeps. 1600 is sufficient for a full
   screen, and 800 for a picture beside text.
2. In the flow of the form, connect the field through the Validate and Store nodes, as you do with the other fields.
3. On a page that shows the rows, add an image. In Properties, select the picture below Shows.
4. Write the alt text with the words of the row, for example `{title}: {photo_shows}`. Ask for these words in the form.

- **Which files:** JPEG, PNG and WebP, up to 20 MiB.
- **What it keeps:** WebCraft makes a new picture from the pixels. So the place and the time of the photo, and all other hidden data, are not in it.
- **Who sees it:** only people who can see the row. The person who operates the server can see it too, if it is not sealed.
- **A row without a picture:** the page shows no image.
- **To change it:** a form that changes a row keeps the old picture, if the person does not select a new one. To remove a picture, make a flow that
  puts an empty text into the field.

### Pictures for certain people only

1. Select the form.
2. Choose **Seal what this form sends** in Properties. The server then locks each picture to your keys before it saves the picture.
3. On the page for the people who have a key, add a value of the row. The page shows it as a link to the locked file. An image cannot show it.
4. Tell your visitors what this protects: put **This form is sealed** on the page. A person who controls the server when a picture arrives can see that picture. After that, no person can open it without a key.

To make the keys and open the files, refer to [Sealing](serving.md#sealing-what-visitors-send).

## Answers are not sealed at first

The server keeps answers as plain text. To seal them, select the form and press **Seal what this form sends** in Properties. The settings of the flow have
the same button. It is one step, and Ctrl+Z takes it back ([Sealing](serving.md#sealing-what-visitors-send)).

## What it cannot do yet

- A number field cannot say "only whole numbers" in the form. Use a Validate node ([gap 12](../dogfood/quiet-ledger.md)).
