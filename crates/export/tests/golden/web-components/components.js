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

part("site-header", `<header class="site-header">
  <nav>
    <ul class="menu">
      <li>
        <a href="index.html">Home</a>
      </li>
      <li>
        <a href="about.html">About</a>
      </li>
    </ul>
  </nav>
</header>
`);

customElements.define(
  "site-layout",
  class extends HTMLElement {
    connectedCallback() {
      this.replaceWith(document.createElement("site-header"), ...this.childNodes);
    }
  },
);
