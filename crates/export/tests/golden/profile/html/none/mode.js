(function () {
  var root = document.documentElement;
  root.setAttribute("data-mode-js", "");
  document.addEventListener("click", function (event) {
    var target = event.target;
    var button = target && target.closest ? target.closest("[data-mode-switch]") : null;
    if (!button) { return; }
    var now = root.getAttribute("data-theme") || (window.matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light");
    var next = now === "dark" ? "light" : "dark";
    root.setAttribute("data-theme", next);
  });
})();
