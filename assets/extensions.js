function installExtensions({esc, enc, current, go, drawer, say, render, refreshPage}) {
  let extensions = [], error = "", loaded = false;
  const dialog = document.createElement("dialog");
  dialog.className = "studioDialog extensionDialog";
  document.body.append(dialog);
  const page = document.getElementById("extensionPage");
  const panels = document.getElementById("extensionPanels");
  const toolbar = document.getElementById("extensionToolbar");
  const route = () => location.pathname.match(/^\/extensions\/([^/]+)\/([^/]+)\/?$/);
  let pageKey = "", panelKey = "";
  const channels = new Map();
  const base = e => "/api/extensions/" + enc(e.name);
  const url = (e, entry) => base(e) + "/files/" + entry.split("/").map(enc).join("/");
  const enabled = () => extensions.filter(e => e.enabled);
  const find = id => enabled().find(e => e.name === id);
  const person = () => jelly.person.by;
  const theme = () => getComputedStyle(document.documentElement).colorScheme === "dark" ? "dark" : "light";
  function themeChanged() { for (const {port} of channels.values()) port?.postMessage({theme:theme()}); }
  new MutationObserver(themeChanged).observe(document.documentElement,{attributes:true,attributeFilter:["class"]});
  matchMedia("(prefers-color-scheme: dark)").addEventListener("change",themeChanged);
  async function request(path, method = "GET", body) {
    const r = await fetch(path, { method, headers: body === undefined ? {} : {"content-type": "application/json"}, body: body === undefined ? undefined : JSON.stringify(body) });
    if (!r.ok) throw Error((await r.json().catch(() => ({}))).error || "Request failed (" + r.status + ")");
    return r.status === 204 ? null : r.json();
  }
  function matches(when, j) {
    return !when?.kind || when.kind === (j?.kind || j?.template?.name);
  }
  function scopeAllows(scope, name) {
    if (typeof name !== "string" || name === "page" || !current().jellies.some(j => j.name === name)) return false;
    return scope.jelly ? name === scope.jelly : !scope.project || current().jellies.some(j => j.name === name && j.project === scope.project);
  }
  function requirePermission(e, permission) {
    if (!e.permissions?.includes(permission)) throw Error("Permission required: " + permission);
  }
  function requireName(scope, name) {
    name ||= scope.jelly;
    if (!scopeAllows(scope, name)) throw Error("Jelly is outside this extension's scope");
    return name;
  }
  async function bridge(e, scope, method, args) {
    const [a,b,c] = args;
    const require = p => requirePermission(e,p);
    const target = n => "/api/jellies/" + enc(requireName(scope,n));
    switch(method) {
      case "list":
        require("jellies.read");
        return current().jellies.filter(j => scopeAllows(scope,j.name));
      case "read":
        require("jellies.read");
        return request(target(a)+"/state");
      case "invoke":
        require("jellies.invoke");
        return request(target(a)+"/do","POST",{verb:b,args:c,by:person()});
      case "open":
        require("jellies.read");
        go(requireName(scope,a));
        return true;
      case "create": {
        require("jellies.create");
        if (!a || typeof a.name !== "string") throw Error("A jelly name is required");
        const project = scope.project || a.project;
        if (scope.jelly || !project || a.name.includes(":") || (scope.project && a.project && a.project !== scope.project)) throw Error("Cannot create outside this project");
        if (!e.contributes?.recipes?.includes(a.recipe)) throw Error("Recipe is not declared by this extension");
        if (!current().projects.some(p=>p.name===project)) throw Error("Project is not available");
        const event=await request("/api/recipes/"+enc(a.recipe),"POST",{name:a.name,project,about:a.about || "",by:person()});
        await refreshPage();
        return event;
      }
      case "storage.get":
        require("extension.storage");
        return request(base(e)+"/storage");
      case "storage.set":
        require("extension.storage");
        if (!a || Array.isArray(a) || typeof a !== "object") throw Error("Storage must be an object");
        return request(base(e)+"/storage","PUT",a);
      case "jobs.list":
        require("jobs.run");
        return (await request(base(e)+"/jobs")).filter(job => scopeAllows(scope,job.jelly));
      case "jobs.run":
        require("jobs.run");
        return runJob(e,a,requireName(scope,b));
      case "jobs.get":
        require("jobs.run");
        { const job=await request(base(e)+"/jobs/"+enc(a)); requireName(scope,job.jelly); return job; }
      case "jobs.cancel":
        require("jobs.run");
        { const job=await request(base(e)+"/jobs/"+enc(a)); requireName(scope,job.jelly); return request(base(e)+"/jobs/"+enc(a),"DELETE"); }
      case "media.list":
        require("media.read");
        return request(target(a)+"/assets");
      case "media.read": {
        require("media.read");
        const n = requireName(scope,a);
        const r = await fetch("/j/"+enc(n)+"/assets/"+enc(b));
        if (!r.ok) throw Error("Could not read media");
        return r.blob();
      }
      case "media.upload": {
        require("media.upload");
        if (typeof b !== "string" || !/\.(?:png|jpe?g|gif|webp|avif|mp4|webm|mov|mp3|wav|ogg|m4a|flac)$/i.test(b) || /[\\/]/.test(b)) throw Error("Expected an image, video or audio file");
        if (!(c instanceof Blob || c instanceof ArrayBuffer)) throw Error("Expected media bytes");
        const r = await fetch(target(a)+"/assets/"+enc(b)+"?by="+enc(person()), {method:"POST",body:c});
        if (!r.ok) throw Error("Could not upload media");
        return r.json();
      }
      default: throw Error("Unknown extension API method");
    }
  }
  function cleanChannels() {
    for (const [frame, session] of channels) if (!frame.isConnected || find(session.extension.name)?.version !== session.extension.version) {
      session.port?.close();
      channels.delete(frame);
    }
  }
  const observer = new MutationObserver(cleanChannels);
  observer.observe(document.body,{childList:true,subtree:true});
  function frame(e, entry, scope, title) {
    const f = document.createElement("iframe");
    f.setAttribute("sandbox","allow-scripts");
    f.referrerPolicy = "no-referrer";
    f.title = title;
    f.src = url(e,entry);
    channels.set(f,{extension:e,scope,port:null});
    return f;
  }
  addEventListener("message", event => {
    if (event.origin !== "null" || event.data?.type !== "jelly-extension:ready") return;
    const found = [...channels].find(([f]) => f.isConnected && f.contentWindow === event.source);
    if (!found) return;
    const [f,session] = found;
    if (session.port || find(session.extension.name)?.version !== session.extension.version) return;
    const channel = new MessageChannel();
    session.port = channel.port1;
    channel.port1.onmessage = async ({data}) => {
      if (!f.isConnected || find(session.extension.name)?.version !== session.extension.version || !data || !Array.isArray(data.args) || !Number.isSafeInteger(data.id)) return;
      try {
        const active = (await request("/api/extensions")).find(e=>e.name===session.extension.name && e.enabled && e.version===session.extension.version);
        if (!active || !f.isConnected) throw Error("Extension is disabled or changed");
        const value = await bridge(active,session.scope,data.method,data.args);
        channel.port1.postMessage({id:data.id,value});
      } catch (e) { channel.port1.postMessage({id:data.id,error:e.message}); }
    };
    f.contentWindow.postMessage({type:"jelly-extension:connect",context:{extension:session.extension.name,...session.scope,theme:theme(),permissions:session.extension.permissions || []}},"*",[channel.port2]);
  });
  jelly.events(async event => {
    cleanChannels();
    const recipients = [...channels.values()].filter(({extension,scope,port}) => port && extension.permissions?.includes("jellies.read") && scopeAllows(scope,event.jelly));
    if (!recipients.length) return;
    const installed = await request("/api/extensions").catch(()=>[]);
    for (const {extension,port} of recipients) if (installed.some(e=>e.name===extension.name && e.enabled && e.version===extension.version)) port.postMessage({event});
  });
  const href = (e,p) => "/extensions/"+enc(e.name)+"/"+enc(p);
  function rail() {
    return '<button id="extensionsOpen"><span aria-hidden="true">▦</span><span class="pn">Extensions</span><span class="ct">'+enabled().length+'</span></button>'+
      enabled().flatMap(e => (e.contributes?.sidebar || []).map(s => '<a href="'+href(e,s.page)+'" class="'+(location.pathname===href(e,s.page)?"on":"")+'"><span aria-hidden="true">↗</span><span class="pn">'+esc(s.title)+'</span></a>')).join("");
  }
  function showPage() {
    const match = route();
    page.hidden = !match;
    document.getElementById("list").hidden = !!match;
    if (!match) {page.replaceChildren();pageKey="";return;}
    if (!loaded) return;
    const e = find(decodeURIComponent(match[1])), p = e?.contributes?.pages?.find(p => p.id===decodeURIComponent(match[2]));
    const query = new URLSearchParams(location.search);
    const jellyName = query.get("jelly");
    const j = current().jellies.find(j => j.name === jellyName);
    const project = j?.project || query.get("project") || null;
    const key = location.href.split("#")[0]+":"+e?.version+":"+Boolean(j);
    if (key===pageKey) return;
    pageKey=key;
    page.innerHTML = '<header class="heading"><h1>'+esc(p?.title || "Extension unavailable")+'</h1><a class="btn" href="/">Home</a></header>';
    if (p && (!jellyName || j)) page.append(frame(e,p.entry,{jelly:jellyName || null,project},p.title));
    else page.insertAdjacentHTML("beforeend",'<p>Install and enable this extension from the CLI, then return here.</p>');
  }
  async function refresh() {
    try {
      const list = await request("/api/extensions");
      extensions = Array.isArray(list) ? list : list.extensions || [];
      error="";
    } catch (e) { error=e.message; }
    loaded=true;
    cleanChannels();
    showPage();
  }
  function actions(location,j) {
    return enabled().flatMap(e => (e.contributes?.actions||[]).filter(a => a.location===location && matches(a.when,j)).map(a => ({e,a})));
  }
  function actionMarkup(location,j,cls="btn") {
    return actions(location,j).map(({e,a}) => '<button class="'+cls+'" data-extension-action="'+esc(e.name)+'/'+esc(a.id)+'" title="'+esc(e.title)+'">'+esc(a.title)+'</button>').join("");
  }
  async function runJob(e, job, name) {
    return request(base(e)+"/jobs","POST",{job,jelly:name,by:person()});
  }
  async function activate(button,j,project) {
    const [id, action] = button.dataset.extensionAction.split("/");
    const e = find(id), a = e?.contributes?.actions?.find(a => a.id===action);
    if (!a || !matches(a.when,j)) return;
    try {
      if (a.page) {
        const q = new URLSearchParams(j ? {jelly:j.name} : project ? {project} : {});
        location.href = href(e,a.page)+(q.size ? "?"+q : "");
      } else if (a.job) {
        requirePermission(e,"jobs.run");
        if (!j) throw Error("Select a jelly before starting this job.");
        await runJob(e,a.job,j.name);
        say(a.title+" started");
      }
    } catch (e) { say(e.message); }
  }
  function select(j) {
    const items = j ? enabled().flatMap(e => (e.contributes?.panels||[]).filter(p => matches(p.when,j) && (p.slot==="jelly.panel" || p.slot?.startsWith("jelly.panel."))).map(p => ({e,p}))) : [];
    const key = JSON.stringify([j?.name,items.map(({e,p}) => [e.name,e.version,p.id])]);
    const markup = j ? actionMarkup("jelly.toolbar",j) : "";
    if (toolbar.innerHTML!==markup) toolbar.innerHTML=markup;
    if (key===panelKey) return;
    panelKey=key;
    panels.replaceChildren();
    panels.hidden=!items.length;
    for (const {e,p} of items) {
      const section = document.createElement("details");
      section.innerHTML="<summary>"+esc(p.title)+" <small>"+esc(e.title)+"</small></summary>";
      section.addEventListener("toggle", () => {
        if (section.open && !section.querySelector("iframe")) section.append(frame(e,p.entry,{jelly:j.name,project:j.project},p.title));
        if (!section.open) section.querySelector("iframe")?.remove();
      });
      panels.append(section);
    }
  }
  function packageCard(e) {
    const id = esc(e.name);
    const entries = [
      ["pages", "page"], ["panels", "panel"], ["actions", "action"],
      ["recipes", "recipe"], ["designs", "design"], ["templates", "template"],
      ["skills", "skill"], ["jobs", "job"]
    ].flatMap(([key,label]) => {
      const n = (key==="jobs" ? e.service : e.contributes)?.[key]?.length;
      return n ? [`<span>${n} ${label}${n===1?"":"s"}</span>`] : [];
    });
    const details = e.enabled ? `<button class="primary" data-details="${id}">Details & settings</button>` : "";
    const versions = e.versions?.length>1 ? `<small>Installed versions · ${esc(e.versions.join(", "))}</small>` : "";
    return `<article class="extensionCard">
      <div class="flow">
        <h3 class="stretch"><span>${esc(e.title || e.name)}</span> <span class="extVersion">v${esc(e.version)}</span></h3>
        <span class="extStatus" data-active="${!!e.enabled}">${e.enabled?"Enabled":"Disabled"}</span>
      </div>
      <p>${esc(e.error || e.description || e.name)}</p>
      <div class="flow extItems">${entries.join("")}</div>
      ${versions}
      <details class="extAccess"><summary>Permissions (${e.permissions?.length||0})</summary>
        <code>${esc((e.permissions||[]).join(", ") || "None")}</code>
      </details>
      <div class="flow">${details}<button data-toggle="${id}">${e.enabled?"Disable":"Enable"} for household</button></div>
    </article>`;
  }
  async function manager() {
    drawer(false);
    await refresh();
    render();
    const content = error ? `<p role="alert">${esc(error)}</p>` : extensions.map(packageCard).join("") || "<p>No extensions installed.</p>";
    dialog.innerHTML=`<div class="flow topline"><h2 class="stretch">Extensions</h2><button data-close>Close ×</button></div>
      <div class="inside">
        <p>Changes apply to everyone in this household.</p>
        ${content}
        <details class="extAccess" ${extensions.length?"":"open"}>
          <summary>Install or update an extension</summary>
          <p>Review the package first. Run these commands on the Jelly host.</p>
          <code>jelly extension check PATH</code><code>jelly extension install PATH --yes</code>
        </details>
        <p role="alert"></p>
      </div>`;
    if (!dialog.open) dialog.showModal();
  }
  async function details(id) {
    const e = find(id);
    if (!e) return;
    dialog.innerHTML='<div class="flow topline"><h2 class="stretch">'+esc(e.title)+'</h2><button data-back>Back</button><button data-close>Close ×</button></div><div class="inside"><div id="extensionDetail">Loading details…</div><p role="alert"></p></div>';
    const box = dialog.querySelector("#extensionDetail");
    const health = e.service && await request(base(e)+"/health").catch(e=>({error:e.message}));
    const needsMedia = e.requires?.includes("media");
    const media = needsMedia && await request("/files/status").catch(()=>null);
    const mediaOk = media?.service==="jelly-media";
    const targets = current().jellies.filter(j=>!j.archived && j.name!=="page");
    const jobs = (e.service?.jobs || []).filter(()=>e.permissions.includes("jobs.run"));
    box.innerHTML=(health?'<div class="summary"><div class="flow"><strong class="stretch">Background service</strong><span class="extStatus" data-active="'+!!health.ok+'">'+(health.ok?"Healthy":"Unavailable")+'</span></div>'+(health.ok?"":'<p>'+esc(health.error || "Check the service on the Jelly host.")+'</p>')+'</div>':"")+
      (needsMedia?'<div class="summary"><div class="flow"><strong class="stretch">Media uploads</strong><span class="extStatus" data-active="'+mediaOk+'">'+(mediaOk?"Connected":"Unavailable")+'</span></div>'+(mediaOk?"":'<p>Check the media companion and /files/ route on this server.</p>')+'</div>':"")+
      (jobs.length?'<h3>Run a job</h3><div class="flow"><select class="stretch" aria-label="Target jelly" data-target>'+targets.map(j=>'<option>'+esc(j.name)+'</option>').join("")+'</select>'+
        jobs.map(job=>'<button class="primary" data-run="'+esc(job.id)+'" '+(targets.length && health?.ok?"":"disabled")+'>'+esc(job.title)+'</button>').join("")+
        '</div><div class="flow"><h3 class="stretch">Recent jobs</h3><button data-history>Refresh history</button></div><div data-runs></div>':"")+
      (e.permissions?.includes("extension.storage")?'<h3>Settings</h3><p>Edit the extension’s stored JSON settings.</p><textarea aria-label="Extension settings" rows="8"></textarea><div class="flow"><button data-save="'+esc(id)+'">Save settings</button><span role="status"></span></div>':"")+
      (e.contributes?.pages||[]).map(p=>'<p><a href="'+href(e,p.id)+'">'+esc(p.title)+' ↗</a></p>').join("");
    if (jobs.length) {
      async function history() {
        const runs = await request(base(e)+"/jobs");
        box.querySelector("[data-runs]").innerHTML=runs.slice(0,10).map(r=>
          '<details class="extensionCard"><summary>'+esc(r.job)+' · '+esc(r.jelly)+' · '+esc(r.status)+' '+Number(r.progress)+'%</summary>'+
          '<small>'+esc(new Date(r.created_ms).toLocaleString())+' · '+esc(r.by)+'</small>'+
          (["queued","running"].includes(r.status)?'<button data-cancel="'+esc(r.id)+'">Cancel job</button>':'')+
          '<pre>'+esc(r.error || r.message || "")+'</pre><pre>'+esc(JSON.stringify(r.result ?? "",null,2))+'</pre></details>').join("") || '<p>No jobs yet.</p>';
      }
      box.addEventListener("click",async ev=>{
        const b=ev.target.closest("[data-history],[data-run],[data-cancel]");
        if (!b) return;
        b.disabled=true;
        try {
          if (b.dataset.run) await runJob(e,b.dataset.run,box.querySelector("[data-target]").value);
          if (b.dataset.cancel) await request(base(e)+"/jobs/"+enc(b.dataset.cancel),"DELETE");
          await history();
        } catch(error) { box.querySelector("[data-runs]").textContent=error.message; }
        finally { b.disabled=false; }
      });
      await history();
    }
    if (box.querySelector("textarea")) box.querySelector("textarea").value=JSON.stringify(await request(base(e)+"/storage"),null,2);
  }
  dialog.addEventListener("click", async event => {
    const b = event.target.closest("button");
    if (!b) return;
    try {
      if (b.hasAttribute("data-close")) dialog.close();
      else if (b.hasAttribute("data-back")) await manager();
      else if (b.dataset.toggle) {
        const e=extensions.find(e=>e.name===b.dataset.toggle);
        if (!e) return;
        b.disabled=true;
        try {
          await request(base(e)+"/enabled","PUT",{enabled:!e.enabled});
          await manager();
        } finally { b.disabled=false; }
      }
      else if (b.dataset.details) await details(b.dataset.details);
      else if (b.dataset.save) {
        const value = JSON.parse(dialog.querySelector("textarea").value);
        await bridge(find(b.dataset.save),{},"storage.set",[value]);
        dialog.querySelector("[role=status]").textContent="Settings saved.";
      }
    } catch(e) {
      const alert = dialog.querySelector("[role=alert]");
      if (alert) alert.textContent=e.message; else say(e.message);
    }
  });
  document.getElementById("rail").addEventListener("click", e => {
    if(e.target.closest("#extensionsOpen")) manager().catch(e=>say(e.message));
    if(route() && e.target.closest("[data-group]")) location.href="/";
  });
  function source(kind,name) { return extensions.find(e=>e.contributes?.[kind]?.includes(name))?.name; }
  return {rail,refresh,select,actionMarkup,activate,source};
}
