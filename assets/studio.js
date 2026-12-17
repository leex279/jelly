function installStudio({esc, enc, project, drawer, refresh, go, current}) {
  const tabs = [
    ["Templates","Reuse & upgrade","Each jelly has its own data and stays linked. You choose when to upgrade."],
    ["Recipes","Start fresh","Copy a built-in starting point and customize it freely. No link or future upgrades."],
    ["Designs","Style a project","Set colors and fonts for jellies that use the project design. Their content stays the same."],
    ["Manage","Track versions","Compare versions and upgrade individual copies across projects. Each keeps its data."]
  ];
  const dialog = document.createElement("dialog");
  document.body.append(dialog);
  const el = id => dialog.querySelector("#st-"+id);
  const button = (action, label, value="", cls="") => `<button type="button" class="${cls}" data-action="${action}" data-value="${esc(value)}">${label}</button>`;
  const options = (values, active, display = v=>v) => values.map(v=>`<option value="${esc(v)}"${v===active?" selected":""}>${esc(display(v))}</option>`).join("");
  const pill = text => `<span class="pill">${esc(text)}</span>`;
  const names = () => current().projects.map(p=>p.name);
  const groups = {
    Everyday:["checklist","handbook","calculator"],
    Learning:["lesson","flashcards","quiz"],
    Architecture:["architecture","network","map"],
    Product:["mockup","wireflow","compare"],
    Decisions:["matrix","experiment","scope","triage"],
    Planning:["roadmap","plan","timeline"],
    Production:["storyboard","video-review","review","monitor"]
  };
  const category = name => Object.keys(groups).find(g=>groups[g].includes(name)) || "Other";
  let example="";
  const exampleFor = name => example || designs.find(d=>d.name===name)?.example || "lesson";
  const label = d => d.title || d.name;
  const recipeTitle = name => recipes.find(r=>r.name===name)?.title || name;
  const designOptions = () => designs.map(d => `<option value="${esc(d.name)}"${design===d.name?" selected":""}>${esc(label(d))}</option>`).join("");
  let p = project || "", templates, recipes, designs, prefs, design, tab, query, filter, chosen, message, busy=false;
  const root = () => `/api/projects/${enc(p)}`;
  const template = name => `/api/templates/${enc(name)}`;
  const behind = t => t.copies.filter(c=>c.version<t.latest).length;
  async function request(url, method="GET", body) {
    const r = await fetch(url, {method, headers:{"content-type":"application/json"},
      body:body && JSON.stringify({...body,by:jelly.person.by})});
    if (!r.ok) throw Error((await r.json().catch(()=>({}))).error || `Request failed (${r.status})`);
    return r.status===204 ? null : r.json();
  }
  async function run(fn) {
    if (busy) return;
    busy=true;
    dialog.setAttribute("aria-busy","true");
    if(el("error")) el("error").textContent="";
    try { await fn(); }
    catch (e) {
      if (!el("error")) screen("Template Studio",button("back","Return to Studio"));
      el("error").textContent=e.message;
    } finally {busy=false; dialog.removeAttribute("aria-busy");}
  }
  function screen(title, content, narrow=false, extra="") {
    dialog.className="studioDialog"+(narrow?" narrow":"");
    dialog.removeAttribute("style");
    dialog.setAttribute("aria-label",title);
    dialog.innerHTML=`<div class="flow topline"><h2 class="stretch">${esc(title)}</h2>${extra}${button("close","Close ×")}</div>
      <div class="inside">${message?`<div role="status" class="summary">${esc(message)}</div>`:""}${content}</div><div role="alert" id="st-error"></div>`;
    message="";
    if (!dialog.open) dialog.showModal();
    dialog.scrollTop=0;
    dialog.querySelector("h2").tabIndex=-1;
    dialog.querySelector("h2").focus({preventScroll:true});
  }
  async function load() {
    [templates,recipes,designs,prefs]=await Promise.all([
      request("/api/templates"),request("/api/recipes"),request("/api/designs"),
      p?request(root()+"/templates"):{default:null,pinned:[]}
    ]);
    design=designs.find(d=>d.projects.includes(p))?.name||"";
  }
  async function start(target, action) {
    drawer(false);
    p=target||project||names()[0]||"";
    tab=0; query=""; filter="All"; chosen="";
    screen("Template Studio","<p>Loading library…</p>");
    await load();
    if (!dialog.open) return;
    if (action==="settings") return settings();
    if (action==="new") return startNew();
    await home();
  }
  function menu(row,x,y) {
    dialog.className="studioDialog context";
    dialog.setAttribute("aria-label","Project actions");
    const id=row.dataset.project;
    dialog.innerHTML=`<div class="stack"><small class="entry">${esc(id)}</small>${button("settings","Project settings",id)}${button("browse","Template Studio",id)}${button("new","New jelly",id)}</div>`;
    dialog.showModal();
    dialog.style.left=Math.max(6,Math.min(x,innerWidth-dialog.offsetWidth-6))+"px";
    dialog.style.top=Math.max(6,Math.min(y,innerHeight-dialog.offsetHeight-6))+"px";
  }
  const rail=document.getElementById("rail");
  rail.addEventListener("contextmenu",e=>{
    const row=e.target.closest(".studioProject");
    if (row) {e.preventDefault();menu(row,e.clientX,e.clientY);}
  });
  rail.addEventListener("click",e=>{
    if (e.target.closest("#studioOpen")) run(()=>start(project));
    const b=e.target.closest(".studioOptions");
    if (b) {const r=b.getBoundingClientRect();menu(b.closest(".studioProject"),r.left,r.bottom);}
  });
  function sample(kind,name,version,large=false,named=null) {
    const params=new URLSearchParams();
    if (p) params.set("project",p);
    if (version) params.set("version",version);
    if (named!==null) params.set("design",named);
    const frame=`<iframe title="${esc(kind==="recipe"?recipeTitle(name):name)} preview" sandbox="allow-scripts" referrerpolicy="no-referrer" ${large?'class="preview" id="st-preview"':'loading="lazy" tabindex="-1" inert'} src="/api/preview/${kind}/${enc(name)}?${esc(params)}"></iframe>`;
    return large?frame:`<span class="sample">${frame}</span>`;
  }
  function tags(t) {
    return (t.name===prefs.default?pill("Default"):"")+(prefs.pinned.includes(t.name)?pill("Pinned"):"")+
      (behind(t)?pill(behind(t)+" behind"):"");
  }
  async function home() {
    const n=templates.reduce((a,t)=>a+behind(t),0);
    const select=names().length?`<select id="st-project" aria-label="Studio project">${options(names(),p)}</select>`:"";
    const pins=prefs.pinned.map(t=>button("template",esc(t),t)).join("");
    const summary=p?`<div class="summary"><div class="flow"><div class="stretch"><small>${esc(p)} · ${esc(design||"Project design")}</small>
      <strong>${prefs.default?esc(prefs.default)+" · Default":"Choose a template each time"}</strong></div>
      ${button("settings","Project settings")}${button("new","+ New jelly","","primary")}</div>
      ${pins?`<div class="flow"><small>Pinned</small>${pins}</div>`:""}</div>`:
      `<div class="summary flow">Choose a home for new jellies. ${button("project","Create project")}</div>`;
    const nav=tabs.map(([t,h],i)=>button("tab",`${t}${i===3&&n?" · "+n:""}<small>${h}</small>`,i,i===tab?"selected":"")).join("");
    const facets=tab===1?["All",...new Set(recipes.map(r=>category(r.name)))]:["All","Pinned","Updates"];
    const search=`<div class="flow"><input id="st-search" class="stretch" type="search" aria-label="Search library" placeholder="Search ${tabs[tab][0].toLowerCase()}…" value="${esc(query)}">
      ${tab===2?`<label class="flow">Preview with <select id="st-example"><option value="">Suggested examples</option>${options([...new Set(designs.map(d=>d.example).filter(Boolean))].sort((a,b)=>recipeTitle(a).localeCompare(recipeTitle(b))),example,recipeTitle)}</select></label>`:
        `<select id="st-filter" aria-label="Filter ${tabs[tab][0].toLowerCase()}">${options(facets,filter)}</select>${tab===1?"":button("save","+ Save from jelly")}`}</div>`;
    screen("Template Studio",summary+`<div class="tabs">${nav}</div><p>${tabs[tab][2]}</p>${search}<div id="st-results"></div>`,false,select);
    await results();
  }
  const matches = t => `${t.name} ${t.title||""} ${t.about||""}`.toLowerCase().includes(query.toLowerCase());
  async function results() {
    const box=el("results");
    if (tab===2) {
      const cards=designs.filter(matches).map(d=>button("design",
        `${sample("recipe",exampleFor(d.name),null,false,d.name)}
        <span class="caption"><span class="flow"><strong class="stretch">${esc(label(d))}</strong>${d.name===design?pill("Current"):"↗"}</span>
        <small>${esc(d.about||"Household design")} · ${d.projects.length} project${d.projects.length===1?"":"s"}</small></span>`,d.name,"card"));
      box.innerHTML=cards.length?`<div class="cards">${cards.join("")}</div>`:button("reset","Clear filters");
      return;
    }
    const items=(tab===1?recipes:templates).filter(matches).filter(t=>filter==="All"||
      (tab===1?category(t.name)===filter:filter==="Updates"?behind(t):prefs.pinned.includes(t.name)));
    if (!items.length) {
      box.innerHTML=templates.length||tab===1?`<p>No matches. ${button("reset","Clear filters")}</p>`:
        `<div class="summary"><h3>Build your template library</h3><p>Save a jelly you want to reuse, or start with a built-in recipe. To install from a trusted catalog, ask your agent to run <code>jelly catalog --install NAME</code>.</p><div class="flow">${button("save","Save from jelly")}${button("tab","Explore recipes",1,"primary")}</div></div>`;
      return;
    }
    if (tab===3) {
      if (!items.some(t=>t.name===chosen)) chosen=items[0].name;
      box.innerHTML=`<div class="split"><div class="stack">${items.map(t=>button("select",`${esc(t.name)} ${tags(t)}<small>v${t.latest} · ${t.copies.length} linked</small>`,t.name,chosen===t.name?"selected":"")).join("")}</div><div class="stack" id="st-detail"></div></div>`;
      return inspector();
    }
    const kind=tab===1?"recipe":"template";
    box.innerHTML=`<div class="cards">${items.map(t=>button(kind,`${sample(kind,t.name,t.latest)}<span class="caption"><span class="flow"><strong class="stretch">${esc(kind==="recipe"?label(t):t.name)}</strong>${t.latest?"v"+t.latest:"↗"}</span><small>${esc(t.about)}</small><span class="flow">${t.latest?tags(t):pill(category(t.name))}</span></span>`,t.name,"card")).join("")}</div>`;
  }
  async function inspector() {
    const detail=el("detail"), t=await request(template(chosen));
    detail.innerHTML=`<h3>${esc(t.name)}</h3>${button("template",sample("template",t.name,t.latest)+`<span class="caption">Expand preview ↗</span>`,t.name,"card")}
      <p>${esc(t.about)}</p><h3>Versions</h3>${t.versions.reverse().map(v=>`<div class="flow entry"><span class="stretch">v${v.version} · ${esc(v.note||v.by)}</span>${button("version","Preview",v.version)}</div>`).join("")}
      <h3>Linked jellies</h3>${t.copies.map(c=>`<div class="flow entry"><span class="stretch">${esc(c.jelly)} · v${c.version}</span>${c.version<t.latest?button("upgrade","Compare & upgrade",c.jelly):pill("Current")}</div>`).join("")||button("remove","Remove unused template",t.name)}`;
  }
  async function palette(url) {
    const r=await fetch(url);
    if (!r.ok) return "<small>No color tokens</small>";
    const css=await r.text();
    const colors=[...new Set(css.split("\n").map(line=>line.match(/^\s*--[^:]+:\s*([^;]+);/)?.[1]).filter(x=>x&&CSS.supports("color",x)&&!x.includes("var(")))];
    return colors.length?`<span class="swatches">${colors.slice(0,7).map(c=>`<span title="${esc(c)}" style="background-color:${esc(c)}"></span>`).join("")}</span>`:"<small>No color tokens</small>";
  }
  async function compareDesign(name) {
    const d=designs.find(item=>item.name===name);
    const [before,after]=await Promise.all([p?palette(`/p/${enc(p)}/design.css`):"",palette(`/api/designs/${enc(name)}/css`)]);
    const recipe=exampleFor(name);
    screen("Compare designs",`<div class="split">
      <div class="stack"><b>Current · ${esc(design||p||"Jelly")}</b>${before}${sample("recipe",recipe)}</div>
      <div class="stack"><b>Preview · ${esc(label(d))}</b>${after}${sample("recipe",recipe,null,false,name)}</div></div>
      <p>Both previews show the ${esc(recipeTitle(recipe))} recipe. Only jellies using project styling will change.</p>
      <div class="flow">${button("back","Back to designs")}${p?button("applyDesign","Use in "+esc(p),name,"primary"):button("project","Create project")}</div>`);
  }
  function noProject() {
    screen("Choose a project",`<p>Create a project first. You can then give it a design and a default template.</p>${button("project","Create project")}`,true);
  }
  function settings() {
    screen(p+" · Project settings",`<label>Default template for new jellies<select id="st-default"><option value="">Choose each time</option>${options(templates.map(t=>t.name),prefs.default)}</select></label>
      <p>Suggested on creation. You can always pick another template or recipe. Existing copies stay unchanged.</p>
      <label>Project design<select id="st-design"><option value="">Project’s own DESIGN.md</option>${designOptions()}</select></label>
      <div id="st-draft"></div><p>Design changes reach existing jellies that use project styling.</p>
      <b>Pinned templates</b><div class="flow">${templates.map(t=>`<label class="flow"><input type="checkbox" name="pinned" value="${esc(t.name)}" ${prefs.pinned.includes(t.name)?"checked":""}>${esc(t.name)}</label>`).join("")||"Save your first template to enable pins."}</div>
      <div class="flow">${button("back","Cancel")}${button("saveSettings","Save settings","","primary")}</div>`,true);
    draft();
  }
  function draft() {
    const name=el("default").value, style=el("design").value;
    el("draft").innerHTML=name?sample("template",name,null,false,style):sample("recipe",exampleFor(style),null,false,style);
  }
  function startNew() {
    if (!p) return noProject();
    const ordered=[...new Set([prefs.default,...prefs.pinned,...templates.map(t=>t.name)].filter(Boolean))];
    screen("New jelly · "+p,`<p>Choose a linked template or start independently from a recipe.</p><div class="stack">${ordered.map(n=>button("template",esc(n)+(n===prefs.default?" · Default":""),n,n===prefs.default?"selected":"")).join("")}${button("tab","Browse recipes →",1)}</div>${button("back","Back to Studio")}`,true);
  }
  async function preview(kind,name,version) {
    const t=kind==="recipe"?recipes.find(r=>r.name===name):await request(template(name));
    const v=version||t.latest;
    const actions=kind==="recipe"?"":button("default",prefs.default===name?"Clear default":"Set as default",name)+button("pin",prefs.pinned.includes(name)?"Unpin":"Pin to project",name)+button("manage","Manage versions",name);
    screen(`${kind==="recipe"?label(t):name}${v?" · v"+v:" · Recipe"}`,`<div class="flow">${button("back","← Studio")}<span class="stretch">${esc(t.about)}</span>${button("desktop","Desktop")}${button("phone","Phone")}</div>
      ${sample(kind,name,v,true)}
      <p>${kind==="recipe"?"Independent copy with example data.":"Linked copy with its own data. Upgrades are optional."} ${t.setup?"Requires agent setup. Ask your agent to follow SETUP.md.":""}</p>
      <div class="flow">${p?button("create",`Create in ${esc(p)}`,name,"primary")+actions:button("project","Create project")}</div>`);
    const create=dialog.querySelector('[data-action="create"]');
    if(create) {create.dataset.kind=kind;create.dataset.version=v||"";}
  }
  function authorize() {
    if(current().members.length&&!current().me) throw Error("Select your household profile on the Jelly page first.");
  }
  async function savePrefs(next) {
    authorize();
    prefs=await request(root()+"/templates","PUT",next);
  }
  async function applyDesign(name) {
    authorize();
    await request(root()+"/design/uses","PUT",{uses:name});
    design=name;
  }
  async function done(text) {
    message=text;
    await load();
    await home();
  }
  const nameInput = name=>`<label>Name<input id="st-name" value="${esc(name)}" required></label>`;
  function nameValue() {
    const name=el("name").value.trim();
    if(!name||name.includes(":")||name==="page") throw Error("Enter a short name without a project prefix.");
    return name;
  }
  function saveDialog() {
    const all=current().jellies.filter(j=>!j.archived).sort((a,b)=>Number(b.project===p)-Number(a.project===p));
    if(!all.length) return screen("Save a template",`<p>First create a jelly you want to reuse.</p>${button("tab","Explore recipes",1)}`,true);
    screen("Save from jelly",`<label>Source jelly<select id="st-source">${options(all.map(j=>j.name))}</select></label>${nameInput(all[0].name.split(":").pop())}
      <label>Version note<input id="st-note" value="Saved from Jelly"></label><p>This copies the view, verbs, current state and assets into a household template. Review the source for private data first. Comments and asks stay behind. The original does not change.</p>
      <div id="st-review" class="summary"></div><div class="flow">${button("back","Cancel")}${button("publish","Save template","","primary")}</div>`,true);
    saveNotice();
  }
  function saveNotice() {
    const t=templates.find(t=>t.name===el("name").value.trim());
    el("review").textContent=t?`Adds v${t.latest+1} to ${t.name}. Existing linked jellies stay on their current versions.`:"Creates a new template with this jelly’s data as the example.";
  }
  async function publish() {
    authorize();
    const name=nameValue(),src=el("source").value,api="/api/jellies/"+enc(src);
    const [j,files]=await Promise.all([request(api),request(api+"/assets")]);
    const old=templates.find(t=>t.name===name);
    const prior=old?await request(template(name)+"/"+old.latest):{};
    const assets=Object.create(null);
    for(const f of files) {
      const r=await fetch(`/j/${enc(src)}/assets/${enc(f)}`);
      if(!r.ok) throw Error("Could not read "+f);
      const data=await r.blob();
      assets[f]=await new Promise((resolve,reject)=>{
        const reader=new FileReader();
        reader.onload=()=>resolve(reader.result.split(",")[1]);
        reader.onerror=()=>reject(reader.error);
        reader.readAsDataURL(data);
      });
    }
    const saved=await request(template(name),"PUT",{view:j.view,verbs:j.verbs,state:j.state,assets,
      doc:prior.doc||j.about||name,setup:prior.setup,setup_files:prior.setup_files,note:el("note").value});
    tab=0;filter="All";query="";
    await done(`Saved ${name} v${saved.version}.`);
  }
  async function upgrade(copy) {
    const t=templates.find(t=>t.name===chosen),from=t.copies.find(c=>c.jelly===copy).version;
    const owner=current().jellies.find(j=>j.name===copy)?.household?.owner;
    screen("Upgrade "+copy,`<div class="split"><div>Current · v${from}${sample("template",chosen,from)}</div><div>Proposed · v${t.latest}${sample("template",chosen,t.latest)}</div></div>
      <p>These are examples. Only ${esc(copy)}${owner?" (owner: "+esc(owner)+")":""} changes. It keeps its data and receives the new view, verbs and template assets.</p>
      <div class="flow">${button("back","Cancel")}${button("confirmUpgrade","Upgrade this copy",copy,"primary")}</div>`);
  }
  async function act(b) {
    const {action:a,value:v,kind,version}=b.dataset;
    if(dialog.classList.contains("context")) return start(v,a);
    switch(a) {
      case "back": return home();
      case "tab": tab=Number(v); query=""; filter="All"; return home();
      case "reset": query="";filter="All";return home();
      case "project": return screen("Create project",nameInput("my-project")+button("makeProject","Create project","","primary"),true);
      case "makeProject": {
        authorize();
        const name=nameValue();
        await request("/api/projects","POST",{name});
        await refresh();
        return start(name);
      }
      case "new":return startNew();
      case "settings":return settings();
      case "saveSettings": {
        const next={default:el("default").value||null,pinned:[...dialog.querySelectorAll("input:checked")].map(node=>node.value)};
        const nextDesign=el("design").value;
        await savePrefs(next);
        if(nextDesign!==design) {
          try {await applyDesign(nextDesign);}
          catch(e){throw Error("Template preferences saved. Design unchanged: "+e.message);}
        }
        return done("Settings saved for "+p);
      }
      case "default":await savePrefs({...prefs,default:prefs.default===v?null:v});return done("Default updated for "+p);
      case "pin":await savePrefs({...prefs,pinned:prefs.pinned.includes(v)?prefs.pinned.filter(n=>n!==v):[...prefs.pinned,v]});return done("Pins updated for "+p);
      case "design":return compareDesign(v);
      case "applyDesign":await applyDesign(v);return done(`Applied ${v} to ${p}.`);
      case "template":case "recipe":return preview(a,v);
      case "version":return preview("template",chosen,Number(v));
      case "desktop":case "phone":el("preview").classList.toggle("phone",a==="phone");break;
      case "manage":tab=3;filter="All";query="";chosen=v;return home();
      case "select":chosen=v;await results();el("detail")?.scrollIntoView({block:"nearest"});break;
      case "create": {
        const existing=new Set(current().jellies.map(j=>j.name));
        let suffix=1,name=v;
        while(existing.has(p+":"+name)) name=v+"-"+(++suffix);
        screen("Create in "+p,nameInput(name)+`<p>${kind==="recipe"?`Independent copy of ${esc(recipeTitle(v))}`:`Linked to ${esc(v)} v${version}`}. Starts with example data.</p><div class="flow">${button("back","Cancel")}${button("make","Create jelly",v,"primary")}</div>`,true);
        Object.assign(dialog.querySelector('[data-action="make"]').dataset,{kind,version});
        break;
      }
      case "make": {
        authorize();
        const body={name:nameValue(),project:p};
        const event=kind==="recipe"?await request("/api/recipes/"+enc(v),"POST",body):
          await request("/api/jellies","POST",{...body,template:{name:v,version:Number(version)}});
        dialog.close();await refresh();
        if(project&&p!==project) location.assign(`/p/${enc(p)}#${enc(event.jelly)}`);
        else go(event.jelly);
        break;
      }
      case "save":return saveDialog();
      case "publish":return publish();
      case "upgrade":return upgrade(v);
      case "confirmUpgrade": {
        authorize();
        const to=templates.find(t=>t.name===chosen).latest;
        const out=await request(template(chosen)+"/upgrade","POST",{copies:[v],to});
        if(out.copies[0].error) throw Error(out.copies[0].error);
        await refresh();return done(`Updated ${v} to v${to}.`);
      }
      case "remove":return screen("Remove "+v+"?",`<p>All saved versions will be removed. This cannot be undone.</p><div class="flow">${button("back","Cancel")}${button("confirmRemoval","Remove template",v)}</div>`,true);
      case "confirmRemoval":authorize();await request(template(v),"DELETE");return done("Removed "+v);
    }
  }
  dialog.addEventListener("click",e=>{
    const b=e.target.closest("[data-action]");
    if(b?.dataset.action==="close"||e.target===dialog&&dialog.classList.contains("context")) dialog.close();
    else if(b) run(()=>act(b));
  });
  dialog.addEventListener("change",e=>run(async()=>{
    switch(e.target.id) {
      case "st-project":p=e.target.value;await load();return home();
      case "st-example":example=e.target.value;return results();
      case "st-filter":filter=e.target.value;return results();
      case "st-design":case "st-default":return draft();
      case "st-source":el("name").value=e.target.value.split(":").pop();saveNotice();break;
    }
  }));
  dialog.addEventListener("input",e=>{
    if(e.target.id==="st-name"&&el("review")) saveNotice();
    if(e.target.id==="st-search") {
      query=e.target.value;
      results().catch(err=>{if(el("error"))el("error").textContent=err.message;});
    }
  });
}
