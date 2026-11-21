// Written by WebCraft. Builds the same pages as its plain export: about.html, not about/.
export default function (eleventyConfig) {
  eleventyConfig.addPassthroughCopy("style.css");
  return { htmlTemplateEngine: "njk" };
}
