// Written by WebCraft. Each element replaces itself with the markup it stands for, so the page holds
// only the elements the designer chose. Define the parts first: the layout inserts them.
function part(name, markup) {
customElements.define(
name,
class extends HTMLElement {
connectedCallback() {
const template = document.createElement("template");
template.innerHTML = markup;
this.replaceWith(template.content);
}
},
);
}

part("wc-top", `<header>
  <p>Shared header</p>
</header>
`);

customElements.define(
  "site-layout",
  class extends HTMLElement {
    connectedCallback() {
      this.replaceWith(document.createElement("wc-top"), ...this.childNodes);
    }
  },
);
