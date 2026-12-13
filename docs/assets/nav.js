// Builds the shared sidebar. Each page sets <body data-page="file.html">.
const NAV = [
  ["Démarrer", [
    ["index.html", "Vue d'ensemble"],
    ["getting-started.html", "Prise en main"],
    ["architecture.html", "Architecture"],
  ]],
  ["SDKs", [
    ["sdk-typescript.html", "SDK TypeScript (@auralyne/sdk)"],
    ["sdk-python.html", "SDK Python (auralyne)"],
    ["sdk-examples.html", "Exemples SDK complets"],
    ["cli-reference.html", "CLI auralyne"],
  ]],
  ["API HTTP", [
    ["api-overview.html", "Référence API"],
    ["auth-scopes.html", "Authentification & scopes"],
    ["openai-compat.html", "Compatibilité OpenAI"],
    ["chats-api.html", "Chats & messages"],
    ["models-runtime.html", "Modèles & runtime"],
    ["tools-api.html", "Tools"],
    ["storage-api.html", "Storage plugins"],
  ]],
  ["Plugins", [
    ["plugins-api.html", "API plugins unifiée"],
    ["plugin-tools.html", "Authoring : outils"],
    ["plugin-skills.html", "Authoring : skills"],
    ["plugin-packs.html", "Authoring : packs"],
    ["plugin-detection.html", "Détection & install (zip/dir)"],
  ]],
  ["MCP", [
    ["mcp-overview.html", "Runtime MCP"],
    ["mcp-connectors.html", "Connecteurs : config & cycle de vie"],
    ["mcp-authoring.html", "Écrire un serveur MCP"],
    ["mcp-examples.html", "Exemples MCP"],
  ]],
  ["Plateforme", [
    ["marketplace.html", "Marketplace v2"],
    ["dev-platform.html", "Developer Platform"],
    ["security.html", "Sécurité"],
  ]],
  ["Guides", [
    ["tutorials.html", "Tutoriels pas à pas"],
    ["agent-loop.html", "Boucle agentique (tool calling)"],
    ["errors-faq.html", "Erreurs & FAQ"],
    ["changelog.html", "Changelog / statut"],
  ]],
];

(function () {
  const cur = document.body.dataset.page || "";
  let html = `<div class="brand"><div class="logo">A</div><div><b>Auralyne</b><small>Developer Docs</small></div></div>`;
  for (const [sec, links] of NAV) {
    html += `<div class="nav-sec">${sec}</div>`;
    for (const [href, label] of links) {
      const active = href === cur ? ' class="nav-link active"' : ' class="nav-link"';
      html += `<a${active} href="${href}">${label}</a>`;
    }
  }
  html += `<div class="nav-sec">Liens</div>
    <a class="nav-link" href="../AURALYNE_API.md">Référence API (Markdown)</a>
    <a class="nav-link" href="../ARCHITECTURE.md">Architecture interne</a>`;
  const el = document.getElementById("sidebar");
  if (el) el.innerHTML = html;
})();
