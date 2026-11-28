export default function (eleventyConfig) {
  eleventyConfig.addPassthroughCopy("style.css");
  return { htmlTemplateEngine: "njk" };
}
