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

part("site-header", `<header class="flex flex-col items-start gap-3 p-4 bg-[#1d2a3a] text-[#ffffff] wide:justify-between wide:items-center wide:py-4 wide:px-8 wide:flex-row">
  <nav>
    <ul class="flex flex-col gap-2 wide:gap-6 wide:flex-row">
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
