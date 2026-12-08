"use strict";(()=>{var E=["--brass","--brass-wash","--cyan","--cyan-wash","--edge","--ink","--ink-2","--ink-3","--panel","--panel-2","--sunk","--token"];var y=e=>Number.isFinite(e)?Math.min(2e4,Math.max(1,e)):1,x=e=>e.replace(/\s+/g," ").trim().slice(0,120),D=e=>Number.isSafeInteger(e)&&e>0;function L(e,n,r){if(typeof e!="object"||e===null)return!1;let t=Object.getPrototypeOf(e);if(t!==Object.prototype&&t!==null)return!1;let o=Object.keys(e),c=e;return o.length===r.length&&r.every(u=>Object.hasOwn(c,u))&&c.v===2&&c.type===n}var A=e=>L(e,"render",["v","type","id","src"])&&D(e.id)&&typeof e.src=="string";var F=new Set(["flowchart-v2","sequence","stateDiagram","classDiagram","er"]),j=["dompurifyConfig","htmlLabels","fontFamily","look","layout"],P='ui-monospace, "SF Mono", "Cascadia Mono", "JetBrains Mono", Menlo, Consolas, "Liberation Mono", monospace',R={noteBkgColor:"--panel-2",noteBorderColor:"--edge",noteTextColor:"--ink",actorBorder:"--edge",textColor:"--ink"},z=[["flowchart","getVertices","getEdges"],["sequence","getActors","getMessages"],["state","getStates","getRelations"],["class","getClasses","getRelations"],["er","getEntities","getRelationships"]],l=class extends Error{kind;line;constructor(n,r,t=null,o){super(r,o),this.kind=n,this.line=t}},v=e=>typeof e=="object"&&e!==null,k=e=>e instanceof Error?e.message:String(e);function B(e){let n=(e??"").trim().split(/[\s,]+/).map(Number),[,,r,t]=n;return n.length!==4||!n.every(Number.isFinite)||!r||!t||r<=0||t<=0?null:{w:y(r),h:y(t)}}function I(e){return e instanceof Map?e.size:Array.isArray(e)?e.length:v(e)?Object.keys(e).length:0}function K(e){let n=z.find(([d])=>e.type.startsWith(d));if(!n||!v(e.db))return null;let[r,t,o]=n,c=e.db,u=d=>{let h=c[d];if(typeof h!="function")throw new Error(`no accessor ${d}`);return h.call(c)},p,f;try{p=u(t),f=u(o)}catch{return null}let S=r==="sequence"&&Array.isArray(f)?f.filter(d=>v(d)&&d.from&&d.to).length:I(f);return{nodes:Math.min(1e4,I(p)),edges:Math.min(1e4,S)}}var V=e=>e.split(/\r\n?|\n/).find(n=>n.trim()!=="")?.trim()??"";function q(e){for(let n of e.querySelectorAll("template"))n.remove();for(let n of e.querySelectorAll("form"))n.replaceWith(...n.childNodes);for(let n of e.querySelectorAll("*"))for(let{name:r,value:t}of Array.from(n.attributes))((r==="href"||r.endsWith(":href"))&&!t.startsWith("#")||r==="src"&&!t.startsWith("data:"))&&n.removeAttribute(r)}function G(e){if(e.parent===e.self)return;let{mermaid:n,surface:r}=e,t=new URL(e.href).origin,o=[...new Set([...e.tokens,...Object.values(R)])],c={startOnLoad:!1,securityLevel:"strict",theme:"base",themeVariables:{fontFamily:P,fontSize:"13px",...Object.fromEntries(Object.entries(R).map(([a,s])=>[a,`var(${s})`]))},themeCSS:e.themeCss,maxTextSize:16384,maxEdges:200,suppressErrorRendering:!0},u=new Set([...Object.keys(n.mermaidAPI.getConfig()),...Object.keys(c),...j,"secure"]);c.secure=[...u],n.initialize(c);let p=a=>{e.parent.postMessage(a,"*")},f=a=>{let s;try{s=a()}catch(g){throw new l("unsupported",k(g))}if(!F.has(s))throw new l("unsupported","this Mermaid type is not supported")},S=async a=>{let s;try{s=await n.parse(a)}catch(i){let m=k(i),w=Number(/line (\d+)/i.exec(m)?.[1]);throw new l("parse",m,w>=1&&w<=300?w:null)}if(!s)throw new l("parse","syntax error");if(Object.keys(s.config??{}).some(i=>!u.has(i)))throw new l("refused","Mermaid found configuration in the source");let{diagramType:g}=s;f(()=>g)},d=async(a,s)=>{try{let{svg:g}=await n.render(`d${String(a)}`,s),i=r.insert(g);if(!i)throw new l("render","the drawing has no usable viewBox");let m=r.serialise(r.resolve(o,"light")),w=r.serialise(r.resolve(o,"dark"));if(m.length>2097152||w.length>2097152)throw new l("render","the drawing is over 2 MiB");return{w:y(i.w),h:y(i.h),light:m,dark:w}}finally{r.clear()}},h=async(a,s)=>{if(s.includes("%%{")||V(s)==="---")throw new l("refused","Mermaid found configuration in the source");if(new TextEncoder().encode(s).length>16384)throw new l("refused","the source is over 16,384 bytes");f(()=>n.detectType(s)),await S(s);let g=await d(a,s).catch(i=>{throw i instanceof l?i:new l("render",k(i),null,{cause:i})});p({v:2,type:"drawn",id:a,...g}),_=n.mermaidAPI.getDiagramFromText(s).then(K).catch(()=>null).then(i=>{i&&p({v:2,type:"model",id:a,...i})})},_=Promise.resolve(),M=!1;e.listen(async a=>{if(a.source!==e.parent||a.origin!==t||!A(a.data)||M)return;let{id:s,src:g}=a.data;M=!0;try{await _,await h(s,g)}catch(i){let m=i instanceof l?i:new l("render",k(i));p({v:2,type:"error",id:s,kind:m.kind,line:m.line,message:x(m.message)})}finally{M=!1}}),p({v:2,type:"ready"})}var U="http://www.w3.org/2000/svg";function W(e){let n=e.createElement("div");return e.body.append(n),{insert(r){n.innerHTML=r,q(n);let t=n.querySelector("svg"),o=B(t?.getAttribute("viewBox")??null);return!t||!o?null:(t.setAttribute("width",String(o.w)),t.setAttribute("height",String(o.h)),o)},resolve(r,t){let o=e.documentElement,c=e.createElement("span");o.setAttribute("data-theme",t),e.body.append(c);try{return Object.fromEntries(r.map(u=>(c.style.color=`var(${u})`,[u,getComputedStyle(c).color])))}finally{c.remove(),o.removeAttribute("data-theme")}},serialise(r){let t=n.querySelector("svg");if(!t)throw new Error("no drawing to serialise");let o=e.createElementNS(U,"style");o.textContent=`:root{${Object.entries(r).map(([c,u])=>`${c}:${u}`).join(";")}}`,t.prepend(o);try{return new XMLSerializer().serializeToString(t)}finally{o.remove()}},clear(){n.replaceChildren()}}}typeof window<"u"&&G({self:window,parent:window.parent,href:location.href,mermaid,themeCss:`/* Mermaid themeCSS of the diagram frame: colour only through var(--token) and, under forced colours, system colours. Mermaid prefixes every rule with the SVG's id. */
.nodeLabel,.node .label,.node .label span,.node .label text,.label text,.cluster-label text,g.classGroup text,.stateLabel text,text.actor>tspan,text.actor{fill:var(--ink);color:var(--ink);}
.label,.label p{color:var(--ink);}
.edgeLabel,.edgeLabel p,.edgeLabel span,.edgeLabel .label span,.labelBkg,.label div .edgeLabel{background-color:var(--panel);color:var(--ink-2);}
.edgeLabel .label text,.edgeLabel .label,.messageText,.labelText,.labelText>tspan,.loopText,.loopText>tspan,.sectionTitle,.sectionTitle>tspan{fill:var(--ink-2);color:var(--ink-2);stroke:none;}
.edgeLabel rect,.edgeLabel .label rect,.relationshipLabelBox,.relationshipLabelBox rect{fill:var(--panel);background-color:var(--panel);opacity:1;}
.noteText,.noteText>tspan{fill:var(--ink);}
.node rect,.node polygon,.node circle,.node ellipse,.node path,.node[data-look] rect,.node[data-look] polygon,.node[data-look] circle,.node[data-look] path,g.stateGroup rect,g.classGroup rect,.entityBox{fill:var(--panel);stroke:var(--edge);stroke-width:1.5px;filter:none;}
.node[data-look] .outer-path,.cluster[data-look] rect,.statediagram-cluster[data-look] rect,.statediagram-cluster[data-look] rect.outer{filter:none;}
.node[data-look] .neo-node,.node[data-look] .neo-line path,.node[data-look] .divider path{stroke:var(--edge);filter:none;}
.node .outer-path path{stroke-width:1.5px;}
.cluster rect,.cluster[data-look] rect,.statediagram-cluster rect,.statediagram-cluster[data-look] rect{fill:var(--sunk);stroke:var(--edge);stroke-width:1px;stroke-dasharray:5,3;}
.statediagram-cluster.statediagram-cluster .inner,.statediagram-cluster .inner{fill:var(--sunk);}
.cluster-label,.cluster text,.cluster span,.cluster-label span,.cluster-label span p,.cluster-label text,.statediagram-cluster text{fill:var(--ink-2);color:var(--ink-2);background:none;}
.flowchart-link,.edgePaths path,.transition,.relation,.relationshipLine,.note-edge{stroke:var(--edge);stroke-width:1.5px;fill:none;}
.flowchart-link.edge-thickness-thick{stroke:var(--ink-2);stroke-width:3px;}
.marker,.marker path,.marker polygon,.marker circle,marker:not(.marker) path,marker:not(.marker) circle,[id*="-barbEnd"] path,.arrowheadPath{stroke:var(--edge);}
.marker,.marker.flowchart-v2 path,.marker.flowchart-v2 polygon,.marker.flowchart-v2 circle,.marker.composition path,.marker.dependency path,[id*="-barbEnd"] path,marker:not(.marker) path,marker:not(.marker) circle,.arrowheadPath{fill:var(--edge);}
.marker.aggregation path,.marker.extension path,.marker.extension polygon,.marker.lollipop circle,.marker.zeroOrOne circle,.marker.zeroOrMore circle{fill:var(--panel);}
.marker.er path,.marker.cross path,marker[id$="-crosshead"] path,marker[id$="stickTopArrowHead"] path,marker[id$="stickBottomArrowHead"] path{fill:none;}
.arrowMarkerPath,defs [id$="-barbEnd"]{fill:var(--edge);stroke:var(--edge);}
.marker.cross{stroke:var(--edge);}
span{fill:var(--ink);color:var(--ink);}
/* Mermaid writes the class diagram's relation markers with !important; only !important answers it. */
[id$="-compositionStart"],[id$="-compositionEnd"],[id$="-dependencyStart"],[id$="-dependencyEnd"],.composition,.dependency{fill:var(--edge)!important;stroke:var(--edge)!important;}
[id$="-extensionStart"],[id$="-extensionEnd"],[id$="-aggregationStart"],[id$="-aggregationEnd"],.extension,.aggregation{stroke:var(--edge)!important;}
[id$="-lollipopStart"],[id$="-lollipopEnd"],.lollipop{fill:var(--panel)!important;stroke:var(--edge)!important;}
.marker.er{stroke:var(--edge)!important;}
line{fill:none;}
.actor-man circle{fill:var(--panel);}
.actor,rect.actor.outer-path[data-look]{fill:var(--panel);stroke:var(--edge);stroke-width:1.5px;filter:none;}
.actor-line{stroke:var(--edge);stroke-width:1px;stroke-dasharray:1,4;stroke-linecap:round;}
.messageLine0{stroke:var(--edge);stroke-width:1.5px;}
.messageLine1{stroke:var(--edge);stroke-width:1.5px;stroke-dasharray:2,3;}
[id$="-arrowhead"] path,[id$="-crosshead"] path{fill:var(--edge);stroke:var(--edge);}
.sequenceNumber{fill:var(--panel);}
[id$="-sequencenumber"]{fill:var(--edge);}
.activation0,.activation1,.activation2{fill:var(--panel-2);stroke:var(--edge);}
.loopLine{stroke:var(--edge);stroke-width:1px;stroke-dasharray:5,3;fill:none;}
.labelBox{fill:var(--panel);stroke:var(--edge);stroke-width:1px;stroke-dasharray:5,3;filter:none;}
.note,rect.note[data-look],.state-note,.statediagram-note rect{fill:var(--panel-2);stroke:var(--edge);stroke-width:1px;filter:none;}
.node circle.state-start,.node .fork-join{fill:var(--ink);stroke:var(--ink);}
.node circle.state-end{fill:var(--ink);stroke:var(--panel);}
.end-state-inner{fill:var(--panel);}
.statediagram-state rect.divider{fill:var(--sunk);stroke:var(--edge);}
.statediagram-state .divider{stroke:var(--edge);}
.divider,.divider path,g.classGroup line,.node .divider path{stroke:var(--edge);stroke-width:1px;}
.node .row-rect-odd path{fill:var(--panel);stroke:none;}
.node .row-rect-even path{fill:var(--panel-2);stroke:none;}
.label.attribute-keys,.label.attribute-keys span,.annotation-group .nodeLabel,.annotation-group span,.label.attribute-comment span{color:var(--ink-3);fill:var(--ink-3);}
.node.human rect,.node.human polygon,.node.human path,.node.human[data-look] rect,.node.human[data-look] polygon{stroke:var(--brass);fill:var(--brass-wash);stroke-width:1.5px;}
.node.agent rect,.node.agent polygon,.node.agent path,.node.agent[data-look] rect,.node.agent[data-look] polygon{stroke:var(--cyan);fill:var(--cyan-wash);stroke-width:1.5px;}
.node.human .nodeLabel::before{content:"human";color:var(--brass);border:1px solid var(--brass);font-size:9px;padding:0 3px;margin-right:5px;letter-spacing:0.04em;}
.node.agent .nodeLabel::before{content:"agent";color:var(--cyan);border:1px solid var(--cyan);font-size:9px;padding:0 3px;margin-right:5px;letter-spacing:0.04em;}
@media (forced-colors: active){
text,tspan{fill:CanvasText;}
defs [id$="-barbEnd"]{fill:CanvasText;stroke:CanvasText;}
.actor-man,.actor-man line,.actor-man circle{stroke:CanvasText;}
.actor-man circle{fill:Canvas;}
[id$="-compositionStart"],[id$="-compositionEnd"],[id$="-dependencyStart"],[id$="-dependencyEnd"],.composition,.dependency{fill:CanvasText!important;stroke:CanvasText!important;}
[id$="-extensionStart"],[id$="-extensionEnd"],[id$="-aggregationStart"],[id$="-aggregationEnd"],.extension,.aggregation{stroke:CanvasText!important;}
[id$="-lollipopStart"],[id$="-lollipopEnd"],.lollipop{fill:Canvas!important;stroke:CanvasText!important;}
.marker.er{stroke:CanvasText!important;}
.marker.cross{stroke:CanvasText;}
span{fill:CanvasText;color:CanvasText;}
line{fill:none;}
.node rect,.node polygon,.node circle,.node ellipse,.node path,.node[data-look] rect,.node[data-look] polygon,.node[data-look] circle,.node[data-look] path,g.stateGroup rect,g.classGroup rect,.actor,.labelBox,.entityBox,.note,.state-note,.statediagram-note rect,.activation0,.activation1,.activation2,.sequenceNumber,.end-state-inner,.node .row-rect-odd path,.node .row-rect-even path{fill:Canvas;stroke:CanvasText;}
.node .row-rect-odd path,.node .row-rect-even path{stroke:none;}
.node[data-look] .neo-node,.node[data-look] .neo-line path,.node[data-look] .divider path,.node .outer-path path{stroke:CanvasText;}
.cluster rect,.cluster[data-look] rect,.statediagram-cluster rect,.statediagram-cluster[data-look] rect,.statediagram-state rect.divider{fill:Canvas;stroke:CanvasText;}
.statediagram-cluster.statediagram-cluster .inner,.statediagram-cluster .inner{fill:Canvas;}
.flowchart-link,.flowchart-link.edge-thickness-thick,.edgePaths path,.transition,.relation,.relationshipLine,.note-edge,.actor-line,.messageLine0,.messageLine1,.loopLine,.divider,.divider path,.statediagram-state .divider,g.classGroup line{stroke:CanvasText;}
.marker,.marker path,.marker polygon,.marker circle,.arrowMarkerPath,.arrowheadPath,marker:not(.marker) path,marker:not(.marker) circle,[id$="-arrowhead"] path,[id$="-crosshead"] path,[id$="-sequencenumber"]{fill:CanvasText;stroke:CanvasText;}
.marker.aggregation path,.marker.extension path,.marker.extension polygon,.marker.lollipop circle,.marker.zeroOrOne circle,.marker.zeroOrMore circle{fill:Canvas;}
.marker.er path,.marker.cross path,marker[id$="-crosshead"] path,marker[id$="stickTopArrowHead"] path,marker[id$="stickBottomArrowHead"] path{fill:none;}
.node circle.state-start,.node circle.state-end,.node .fork-join{fill:CanvasText;stroke:CanvasText;}
.nodeLabel,.node .label,.label,.label text,.label p,.edgeLabel,.edgeLabel p,.edgeLabel span,.labelBkg,.cluster-label span,.cluster-label text,.cluster text,.stateLabel text,.messageText,.labelText,.loopText,.noteText,.noteText>tspan,.label.attribute-keys,.label.attribute-keys span,.annotation-group .nodeLabel,.annotation-group span,.label.attribute-comment span,text.actor,text.actor>tspan{color:CanvasText;fill:CanvasText;background:Canvas;}
.edgeLabel rect,.edgeLabel .label rect,.relationshipLabelBox,.relationshipLabelBox rect{fill:Canvas;}
.node.human rect,.node.human polygon,.node.human path,.node.agent rect,.node.agent polygon,.node.agent path,.node.human[data-look] rect,.node.human[data-look] polygon,.node.agent[data-look] rect,.node.agent[data-look] polygon{fill:Canvas;stroke:Highlight;}
.node.human .nodeLabel::before,.node.agent .nodeLabel::before{color:CanvasText;border-color:CanvasText;}
}
`,tokens:E,surface:W(document),listen:e=>{window.addEventListener("message",n=>{e(n)})}});})();
