function installStudio({esc, enc, project, drawer, refresh, go, current, extensionUI}) {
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
    Production:["storyboard","review","monitor"]
  };
  const category = name => recipes?.find(r=>r.name===name)?.category || Object.keys(groups).find(g=>groups[g].includes(name)) || "Other";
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
    for (const t of templates) t.extension ||= extensionUI.source("templates",t.name);
    for (const d of designs) d.extension ||= extensionUI.source("designs",d.name);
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
    dialog.dataset.project=id;
    dialog.innerHTML=`<div class="stack"><small class="entry">${esc(id)}</small>${button("settings","Project settings",id)}${button("browse","Template Studio",id)}${button("new","New jelly",id)}${extensionUI.actionMarkup("project.context",null)}</div>`;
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
  // A small diagram of the task stays legible at card size. Only the expanded
  // preview needs to load a live recipe. Never interpolate user data into SVG.
  const recipeThumbnail = (() => {
    const ink="var(--ink)", paper="var(--card)", accent="var(--art)", faint="var(--tint)";
    const box=(x,y,w,h,fill=paper,r=9,stroke="none") =>
      `<rect x="${x}" y="${y}" width="${w}" height="${h}" rx="${r}" fill="${fill}" stroke="${stroke}" stroke-width="1.5"/>`;
    const dot=(x,y,r,fill=accent) => `<circle cx="${x}" cy="${y}" r="${r}" fill="${fill}"/>`;
    const line=(d,stroke=accent,w=3) =>
      `<path d="${d}" fill="none" stroke="${stroke}" stroke-width="${w}" stroke-linecap="round" stroke-linejoin="round"/>`;
    const text=(x,y,s,size=16,fill=ink,anchor="middle") =>
      `<text x="${x}" y="${y}" fill="${fill}" font-size="${size}" font-weight="650" text-anchor="${anchor}">${s}</text>`;
    const tick=(x,y) => dot(x,y,10)+line(`M${x-4} ${y}l3 3 6-7`,paper,2.5);
    const arrow=(x,y) => line(`M${x} ${y}h26m-6 -6 6 6-6 6`);
    const rows=(items,draw) => items.map(draw).join("");
    const play=(x,y) => dot(x,y,18)+`<path d="M${x-5} ${y-9}l14 9-14 9z" fill="${paper}"/>`;
    const art = {
      architecture: () => arrow(92,69)+arrow(200,69)+
        rows(["Web","API","Data"],(s,i)=>box(12+i*108,45,80,48,i===1?accent:paper,10,accent)+text(52+i*108,75,s,17,i===1?paper:ink)),
      calculator: () => box(24,18,272,104)+
        rows([53,87],(v,i)=>box(42,43+40*i,104,6,faint,3)+box(42,43+40*i,v,6,accent,3)+dot(42+v,46+40*i,9)+dot(42+v,46+40*i,4,paper))+
        text(222,54,"Per year",15)+text(222,89,"€98.11",28,accent),
      checklist: () => box(48,12,224,116)+rows(["Tickets","Plants","Windows"],(s,i)=>
        (i===0?tick(76,36):box(67,27+34*i,18,18,paper,5,accent))+text(98,42+34*i,s,16,ink,"start")+
        dot(245,36+34*i,12,faint)+text(245,41+34*i,["T","K","T"][i],13,accent)),
      compare: () => rows(["A","B"],(s,i)=>{
        const x=27+140*i;
        return box(x,22,126,96,paper,10,i?accent:"none")+text(x+20,47,s,17,accent)+
          (i?tick(x+104,41)+box(x+14,60,98,19,faint)+box(x+14,87,98,15,accent)
            :box(x+14,60,38,43,faint)+box(x+59,61,51,9,faint)+box(x+59,78,51,24,accent));
      }),
      experiment: () => box(25,18,270,104)+text(42,53,"Before",15,ink,"start")+text(42,96,"After",15,ink,"start")+
        box(105,35,169,26,faint,6)+box(105,78,67,26,accent,6)+text(231,54,"200 ms",15)+text(221,98,"−60%",21,accent),
      flashcards: () => box(53,34,214,92,accent)+box(47,25,226,92,faint)+box(41,15,238,92,paper,10,accent)+
        text(160,47,"What does",16)+text(160,79,"HTTP 404 mean?",21,accent),
      handbook: () => box(45,22,230,102,faint)+box(45,16,114,102)+box(161,16,114,102)+
        text(101,48,"Wi-Fi",19,accent)+line("M68 68h67M68 84h52M183 68h67M183 84h53M183 48h29",faint,7)+
        line("M242 16v30l-7-6-7 6V16",accent,5),
      lesson: () => line("M77 36h166",faint,6)+line("M77 36h83",accent,6)+tick(77,36)+dot(160,36,17)+
        text(160,42,"2",17,paper)+dot(243,36,14,paper)+text(243,41,"3",15)+box(45,67,230,52)+text(160,99,"What happens next?",18),
      map: () => line("M65 36L160 70 70 105M160 70L240 34M160 70L252 105M240 34L252 105",accent,2)+
        rows([[65,36],[70,105],[240,34],[252,105]],([x,y])=>dot(x,y,17)+dot(x,y,12,paper))+
        box(118,49,84,42,accent)+text(160,76,"Core",18,paper),
      matrix: () => box(34,12,252,116)+text(163,39,"Cost",15)+text(239,39,"Fit",15)+
        rows(["A","B"],(s,i)=>text(68,72+34*i,s,17)+rows([0,1],j=>box(130+76*j,51+34*i,66,28,i===j?accent:faint,6)+
        text(163+76*j,71+34*i,[[9,6],[5,8]][i][j],16,i===j?paper:ink))),
      mockup: () => box(35,16,207,107,paper,9,accent)+box(47,28,183,12,faint)+box(47,49,46,61,faint)+
        box(105,49,108,32,accent)+box(105,91,58,8,faint)+box(212,34,72,97,paper,11,ink)+
        box(221,48,54,30,accent)+box(221,86,54,10,faint)+box(236,117,24,4,ink),
      monitor: () => box(27,16,266,108)+dot(51,42,6)+text(66,48,"Running",17,ink,"start")+text(249,49,"72%",21,accent)+
        line("M44 94h31l16-20 21 29 18-40 22 30h32l14-10 14 10h62"),
      network: () => line("M160 46v27M60 92V73h200v19")+
        box(104,12,112,42,accent)+text(160,39,"Router",18,paper)+
        rows(["Wi-Fi","PC","NAS"],(s,i)=>box(17+100*i,89,86,38)+text(60+100*i,114,s,16)),
      plan: () => box(42,13,236,114)+line("M72 38v65",faint,4)+tick(72,38)+dot(72,70,10)+dot(72,70,4,paper)+dot(72,102,9,faint)+
        rows(["Plan","Build","Verify"],(s,i)=>text(95,44+32*i,s,17,i===1?accent:ink,"start"))+box(180,56,81,27,faint)+text(220,75,"Active",14,accent),
      quiz: () => text(160,34,"Pick an answer",19)+rows(["A","B","C","D"],(s,i)=>{
        const x=48+(i%2)*116,y=i<2?48:89;
        return box(x,y,108,34,i===1?accent:paper)+text(x+54,y+23,s,17,i===1?paper:ink);
      }),
      review: () => box(33,16,254,108)+text(54,48,"Code changes",17,ink,"start")+tick(262,42)+
        box(48,59,224,24,"var(--jy-bad-soft)",5)+text(60,77,"−  retry(1)",16,"var(--jy-bad)","start")+
        box(48,88,224,24,"var(--jy-good-soft)",5)+text(60,106,"+  retry(3)",16,"var(--jy-good)","start"),
      roadmap: () => box(22,12,276,116)+rows(["Now","Next","Later"],(s,i)=>text(74+i*86,39,s,15))+
        box(42,51,112,17,accent)+box(120,74,87,17,accent)+box(183,97,96,17,faint),
      scope: () => box(41,14,238,112)+line("M70 34v68h178",ink,2)+text(88,44,"Value",14,ink,"start")+text(247,119,"Effort",14,ink,"end")+
        dot(100,65,11)+dot(154,51,7)+dot(192,82,13,faint)+dot(225,53,9,faint)+dot(131,89,6),
      storyboard: () => rows(["Hook","Demo","Outro"],(s,i)=>{
        const x=13+100*i;
        return box(x,23,94,93,paper)+box(x+8,31,78,48,faint,5)+text(x+47,101,s,15)+
          (i===1?play(x+47,55):text(x+47,64,i?"03":"01",24,accent));
      }),
      timeline: () => line("M31 70h258",accent,4)+dot(72,70,9)+dot(160,70,9)+dot(248,70,9)+
        text(72,48,"Deploy",16)+text(160,104,"Alert",16)+text(248,48,"Fixed",16)+text(160,126,"09:42",14,accent),
      triage: () => rows(["Urgent","Next","Later"],(s,i)=>{
        const x=18+97*i;
        return box(x,17,90,106)+text(x+45,43,s,15)+rows(Array(3-i).fill(0),(_,j)=>box(x+12,55+j*20,66,14,i?faint:accent,4));
      }),
      wireflow: () => line("M115 70h41V39h49M156 70v31h49")+
        box(22,49,98,42,accent)+text(71,76,"Start",18,paper)+box(192,17,105,43)+text(244,45,"Sign in",16)+
        box(192,80,105,43)+text(244,108,"Join",16)
    };
    return name => {
      const thumbnail=recipes.find(r=>r.name===name)?.thumbnail;
      if (thumbnail?.startsWith("/api/extensions/")) return `<img class="recipeArt" alt="" src="${esc(thumbnail)}" loading="lazy">`;
      if (!Object.hasOwn(art,name)) return sample("recipe",name);
      return `<svg class="recipeArt" data-group="${category(name)}" viewBox="0 0 320 140" aria-hidden="true">${art[name]()}</svg>`;
    };
  })();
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
    const facets=tab===1?["All",...new Set(recipes.map(r=>category(r.name))),...new Set(recipes.map(r=>r.extension?"Extension: "+r.extension:"Built-in"))]:["All","Pinned","Updates",...new Set(templates.filter(t=>t.extension).map(t=>"Extension: "+t.extension))];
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
        <small>${esc(d.about||"Household design")}${d.extension?" - "+esc(d.extension):""} · ${d.projects.length} project${d.projects.length===1?"":"s"}</small></span>`,d.name,"card"));
      box.innerHTML=cards.length?`<div class="cards">${cards.join("")}</div>`:button("reset","Clear filters");
      return;
    }
    const items=(tab===1?recipes:templates).filter(matches).filter(t=>filter==="All"||
      (tab===1?category(t.name)===filter || (t.extension?"Extension: "+t.extension:"Built-in")===filter:filter.startsWith("Extension: ")?filter==="Extension: "+t.extension:filter==="Updates"?behind(t):prefs.pinned.includes(t.name)));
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
    const cards=items.map(t=>{
      const thumb=kind==="recipe"?recipeThumbnail(t.name):sample(kind,t.name,t.latest);
      const title=kind==="recipe"?label(t):t.name;
      return button(kind,`${thumb}<span class="caption">
        <span class="flow"><strong class="stretch">${esc(title)}</strong>${t.latest?"v"+t.latest:"↗"}</span>
        <small>${esc(t.about)}</small>
        <span class="flow">${t.latest?tags(t):pill(category(t.name))}${t.extension?pill(t.extension):""}</span></span>`,t.name,"card");
    });
    box.innerHTML=`<div class="cards">${cards.join("")}</div>`;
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
    const ext=e.target.closest("[data-extension-action]");
    if (ext) { dialog.close(); return extensionUI.activate(ext,null,dialog.dataset.project); }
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
