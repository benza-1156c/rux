// Pure helpers for the Rux VS Code extension. Kept free of the `vscode`
// module so they can be unit-tested with plain Node.

const FIELDS = [
  ["title", "Page title (also og:title and twitter:title)"],
  ["description", "Meta description (also og/twitter description)"],
  ["image", "Social preview image URL"],
  ["url", "Canonical URL"],
  ["site_name", "Open Graph site name"],
  ["og_type", "Open Graph type, e.g. website or article"],
  ["twitter_card", "Twitter card type, e.g. summary_large_image"],
  ["twitter_site", "Twitter @handle of the site"],
];

/**
 * True when `offset` is at a field-name position inside a `seo! { ... }` macro.
 */
function seoMacroContext(text, offset) {
  const before = text.slice(0, offset);

  const macroIndex = before.lastIndexOf("seo!");
  if (macroIndex === -1) return false;

  const open = before.indexOf("{", macroIndex);
  if (open === -1) return false;

  // Walk the macro body: are we still inside it, and not inside a string?
  let depth = 0;
  let inString = false;
  let escaped = false;
  for (let index = open; index < before.length; index++) {
    const char = before[index];
    if (inString) {
      if (escaped) escaped = false;
      else if (char === "\\") escaped = true;
      else if (char === '"') inString = false;
      continue;
    }
    if (char === '"') inString = true;
    else if (char === "{") depth += 1;
    else if (char === "}") {
      depth -= 1;
      if (depth === 0) return false;
    }
  }
  if (depth <= 0 || inString) return false;

  // Only suggest at a field-name position: since the last `{` or `,` there is
  // nothing but whitespace and an optional partial identifier.
  const start = Math.max(before.lastIndexOf("{"), before.lastIndexOf(",")) + 1;
  const segment = before.slice(start);
  return /^\s*[A-Za-z_]*$/.test(segment);
}

module.exports = { FIELDS, seoMacroContext };
