// Turns the page the browser has loaded into one HTML file that looks the same
// and runs nothing: `jelly capture`. Answers with the file's text.
(async () => {
  const abs = (u, base = document.baseURI) => { try { return new URL(u, base).href; } catch { return u; } };
  // Stylesheets go inline, with the addresses inside them made whole.
  const inlined = (css, base) => css.replace(/url\(\s*(['"]?)(?!data:|#)([^'")]+)\1\s*\)/g, (_, q, u) => `url(${q}${abs(u, base)}${q})`);
  for (const link of document.querySelectorAll('link[rel~="stylesheet"]')) {
    try {
      const style = document.createElement("style");
      style.textContent = inlined(await (await fetch(link.href)).text(), link.href);
      if (link.media) style.media = link.media;
      link.replaceWith(style);
    } catch { link.href = abs(link.getAttribute("href")); }
  }
  // Rules a script put into a sheet (CSS-in-JS) are not in the element's text.
  const rules = (sheet) => { try { return [...sheet.cssRules].map((r) => r.cssText).join("\n"); } catch { return ""; } };
  for (const style of document.querySelectorAll("style")) {
    if (!style.textContent.trim() && style.sheet) style.textContent = rules(style.sheet);
  }
  for (const sheet of document.adoptedStyleSheets || []) {
    document.head.append(Object.assign(document.createElement("style"), { textContent: rules(sheet) }));
  }
  // What the person typed or ticked, and what a canvas drew.
  for (const e of document.querySelectorAll("input, textarea, select")) {
    if (e.type === "checkbox" || e.type === "radio") e.toggleAttribute("checked", e.checked);
    else if (e.tagName === "TEXTAREA") e.textContent = e.value;
    else if (e.tagName === "SELECT") for (const o of e.options) o.toggleAttribute("selected", o.selected);
    else if (e.type !== "password" && e.type !== "file") e.setAttribute("value", e.value);
  }
  for (const c of document.querySelectorAll("canvas")) {
    try { c.replaceWith(Object.assign(new Image(), { src: c.toDataURL(), width: c.width, height: c.height, className: c.className, style: c.style.cssText })); } catch { /* a tainted canvas stays empty */ }
  }
  // Nothing in the file runs or leaves.
  for (const e of document.querySelectorAll('script, noscript, template, link[rel~="preload"], link[rel~="modulepreload"], link[rel~="prefetch"], meta[http-equiv], base')) e.remove();
  for (const e of document.querySelectorAll("*")) {
    for (const a of [...e.attributes]) {
      if (/^on/i.test(a.name) || (/^(href|src|action|formaction|xlink:href)$/i.test(a.name) && /^\s*javascript:/i.test(a.value))) e.removeAttribute(a.name);
    }
  }
  // Pictures and links keep working from wherever the file is opened.
  for (const e of document.querySelectorAll("img")) { if (e.currentSrc) e.setAttribute("src", e.currentSrc); e.removeAttribute("srcset"); e.removeAttribute("loading"); }
  for (const e of document.querySelectorAll("source[srcset]")) e.remove();
  for (const a of ["src", "href", "poster"]) {
    for (const e of document.querySelectorAll(`[${a}]`)) { const v = e.getAttribute(a); if (v && !/^(data:|#|mailto:|tel:)/.test(v)) e.setAttribute(a, abs(v)); }
  }
  for (const e of document.querySelectorAll("[style]")) e.setAttribute("style", inlined(e.getAttribute("style"), document.baseURI));
  return "<!doctype html>\n" + document.documentElement.outerHTML;
})()
