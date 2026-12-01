(function () {
  var ORIGIN = "https://www.youtube-nocookie.com/embed/";
  function show() {
    var buttons = document.querySelectorAll("[data-video] [data-video-play]");
    for (var i = 0; i < buttons.length; i++) { buttons[i].hidden = false; }
  }
  show();
  if (typeof MutationObserver === "function") {
    new MutationObserver(show).observe(document.documentElement, { childList: true, subtree: true });
  }
  document.addEventListener("click", function (event) {
    var target = event.target;
    var button = target && target.closest ? target.closest("[data-video-play]") : null;
    var figure = button && button.closest ? button.closest("[data-video]") : null;
    if (!figure) { return; }
    var id = figure.getAttribute("data-video") || "";
    if (!/^[A-Za-z0-9_-]{11}$/.test(id)) { return; }
    var link = figure.querySelector("a");
    var words = link ? link.textContent : "";
    var found = /^Watch \u201c([\s\S]*)\u201d on YouTube$/.exec(words);
    var frame = document.createElement("iframe");
    frame.setAttribute("src", ORIGIN + id);
    frame.setAttribute("title", found ? found[1] : words);
    frame.setAttribute("loading", "lazy");
    frame.setAttribute("referrerpolicy", "strict-origin-when-cross-origin");
    frame.setAttribute("allow", "encrypted-media; picture-in-picture; fullscreen");
    frame.setAttribute("allowfullscreen", "");
    var poster = figure.querySelector("img");
    if (poster && poster.parentNode === figure) { figure.replaceChild(frame, poster); } else { figure.insertBefore(frame, figure.firstChild); }
    figure.removeChild(button);
    frame.focus();
  });
})();
