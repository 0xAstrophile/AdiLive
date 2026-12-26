import * as THREE from 'three';
import {GLTFLoader} from 'three/addons/loaders/GLTFLoader.js';
import {MeshoptDecoder} from 'three/addons/libs/meshopt_decoder.module.js';
const cv=document.getElementById('head');
const renderer=new THREE.WebGLRenderer({canvas:cv,antialias:true,alpha:true,stencil:false,powerPreference:'high-performance'});
let pixelRatio=Math.min(devicePixelRatio||1,1);renderer.setPixelRatio(pixelRatio);
const scene=new THREE.Scene();
const camera=new THREE.PerspectiveCamera(28,720/820,.01,100);
scene.add(new THREE.AmbientLight(0xffd9b0,1.6));
const key=new THREE.DirectionalLight(0xffffff,2.4);key.position.set(2,3,4);scene.add(key);
const rim=new THREE.DirectionalLight(0xff7a1a,2);rim.position.set(-3,1,-2);scene.add(rim);
let mesh=null,morphs={},talkingUntil=0,hue=24;const morphMeshes=[];
window.__talk=ms=>{talkingUntil=Date.now()+ms};
window.__hue=h=>{hue=h;applyColor()};
const solid=new THREE.MeshPhongMaterial({color:0xff8a3d,shininess:18,specular:0x552200,transparent:true,opacity:.96});
const wire=new THREE.MeshBasicMaterial({color:0xffc08a,wireframe:true,transparent:true,opacity:.5});

solid.onBeforeCompile=sh=>{
 sh.vertexShader=sh.vertexShader.replace('#include <common>','#include <common>\nvarying vec3 vLocal;varying vec3 vNorm;')
  .replace('#include <project_vertex>','vLocal=transformed;vNorm=normalize(normalMatrix*normal);\n#include <project_vertex>');
 sh.fragmentShader=sh.fragmentShader.replace('#include <common>',`#include <common>
  varying vec3 vLocal;varying vec3 vNorm;uniform vec3 uLine;`)
  .replace('#include <dithering_fragment>',`
   vec3 an=abs(normalize(vNorm));
   vec2 uv1=vLocal.xy*18.0;vec2 uv2=vLocal.zy*18.0;
   vec2 g1=abs(fract(uv1)-.5)/max(fwidth(uv1),vec2(1e-4));
   vec2 g2=abs(fract(uv2)-.5)/max(fwidth(uv2),vec2(1e-4));
   float line1=1.0-min(min(g1.x,g1.y),1.0);
   float line2=1.0-min(min(g2.x,g2.y),1.0);
   float line=mix(line2,line1,an.z);
   float fres=pow(1.0-abs(normalize(vNorm).z),2.0);
   gl_FragColor.rgb=mix(gl_FragColor.rgb,uLine,line*.8+fres*.35);
   #include <dithering_fragment>`);
 sh.uniforms.uLine={value:new THREE.Color(0xffc08a)};solid.userData.shader=sh;};
function applyColor(){const c=new THREE.Color().setHSL(hue/360,.92,.44);solid.color.copy(c);
 wire.color.copy(new THREE.Color().setHSL(hue/360,1,.82));const sh=solid.userData.shader;if(sh)sh.uniforms.uLine.value.copy(wire.color);}

const KEEP=['jawOpen','viseme_aa','viseme_O','mouthSmileLeft','mouthSmileRight','eyeBlinkLeft','eyeBlinkRight','browInnerUp'];
function stripMorphs(o){const dict=o.morphTargetDictionary||{};const keep=KEEP.filter(n=>dict[n]!==undefined);
 const g=o.geometry.clone();const nd={};
 for(const k of Object.keys(g.morphAttributes)){g.morphAttributes[k]=keep.map(n=>g.morphAttributes[k][dict[n]])}
 keep.forEach((n,i)=>nd[n]=i);o.geometry=g;o.morphTargetDictionary=nd;
 o.morphTargetInfluences=keep.map(n=>o.morphTargetInfluences[dict[n]]||0);}
function subdivide(geo,levels){
 let g=geo.index?geo.toNonIndexed():geo;
 for(let l=0;l<levels;l++){
  const pos=g.attributes.position,count=pos.count,out=new THREE.BufferGeometry();
  const attrs={};
  const names=Object.keys(g.attributes);
  for(const n of names){const a=g.attributes[n];attrs[n]=new Float32Array(count*4*a.itemSize)}
  const morphs={};for(const k of Object.keys(g.morphAttributes)){morphs[k]=g.morphAttributes[k].map(a=>new Float32Array(count*4*a.itemSize))}
  const put=(arr,itemSize,src,vi,oi)=>{for(let c=0;c<itemSize;c++)arr[oi*itemSize+c]=src[vi*itemSize+c]};
  const mid=(arr,itemSize,src,a,b,oi)=>{for(let c=0;c<itemSize;c++)arr[oi*itemSize+c]=(src[a*itemSize+c]+src[b*itemSize+c])/2};
  for(let t=0;t<count;t+=3){
   const idx=[t,t+1,t+2],mids=[[t,t+1],[t+1,t+2],[t+2,t]];
   const verts=[...idx,...mids]; // 0,1,2 corners 3,4,5 mids
   const tris=[[0,3,5],[3,1,4],[5,4,2],[3,4,5]];
   tris.forEach((tri,ti)=>{tri.forEach((v,vi)=>{const oi=t*4+ti*3+vi;
     for(const n of names){const a=g.attributes[n];
       if(v<3)put(attrs[n],a.itemSize,a.array,idx[v],oi);
       else if(n==='skinIndex')put(attrs[n],a.itemSize,a.array,mids[v-3][0],oi);
       else mid(attrs[n],a.itemSize,a.array,mids[v-3][0],mids[v-3][1],oi);}
     for(const k of Object.keys(morphs))g.morphAttributes[k].forEach((a,ai)=>{
       if(v<3)put(morphs[k][ai],a.itemSize,a.array,idx[v],oi);
       else mid(morphs[k][ai],a.itemSize,a.array,mids[v-3][0],mids[v-3][1],oi);});
   })});
  }
  for(const n of names){const at=new THREE.BufferAttribute(attrs[n],g.attributes[n].itemSize);if(g.attributes[n].normalized){const d=g.attributes[n].array instanceof Int16Array?32767:g.attributes[n].array instanceof Uint16Array?65535:g.attributes[n].array instanceof Int8Array?127:255;for(let i=0;i<attrs[n].length;i++)attrs[n][i]/=d}out.setAttribute(n,at)}
  for(const k of Object.keys(morphs))out.morphAttributes[k]=morphs[k].map((a,i)=>{if(g.morphAttributes[k][i].normalized)for(let j=0;j<a.length;j++)a[j]/=32767;return new THREE.BufferAttribute(a,g.morphAttributes[k][i].itemSize)});
  out.morphTargetsRelative=g.morphTargetsRelative;g=out;
 }
 return g;
}

new GLTFLoader().setMeshoptDecoder(MeshoptDecoder).load('ai-host/male.glb',g=>{
 scene.add(g.scene);
 const meshes=[];g.scene.traverse(o=>{if(o.isMesh)meshes.push(o)});for(const o of meshes){{mesh=o;
   const mn=o.material.name||'';o.material=mn.includes('head')?solid:(mn.includes('opacity')?new THREE.MeshBasicMaterial({visible:false}):new THREE.MeshBasicMaterial({visible:false}));
   if(!mn.includes('head'))continue;stripMorphs(o);const w=o.isSkinnedMesh?new THREE.SkinnedMesh(subdivide(o.geometry,1),wire):new THREE.Mesh(subdivide(o.geometry,1),wire);w.renderOrder=5;w.frustumCulled=false;o.frustumCulled=false;if(o.skeleton){w.skeleton=o.skeleton;w.bindMatrix.copy(o.bindMatrix)}
   w.morphTargetInfluences=o.morphTargetInfluences;w.morphTargetDictionary=o.morphTargetDictionary;
   window.__wire=w;
   if(o.morphTargetDictionary&&Object.keys(o.morphTargetDictionary).length){morphs=o.morphTargetDictionary;morphMeshes.push(o)}}}
 const head=g.scene.getObjectByName('Head');const p=new THREE.Vector3();head.getWorldPosition(p);
 window.__headPos=p.toArray();
 camera.position.set(p.x,p.y+.03,p.z+.86);camera.lookAt(p.x,p.y+.015,p.z);
 for(const n of ['Bip01_REye','Bip01_LEye']){const e=g.scene.getObjectByName(n);if(e){const p2=new THREE.Vector3();e.getWorldPosition(p2);const pupil=new THREE.Mesh(new THREE.SphereGeometry(.0048,12,8),new THREE.MeshBasicMaterial({color:0x2a1408}));pupil.position.set(p2.x,p2.y,p2.z+.03);scene.add(pupil)}}window.__scene=scene;window.__camera=camera;document.title='loaded';
},undefined,e=>{document.title='err '+e.message});
function setMorph(n,v){for(const m of morphMeshes){const i=m.morphTargetDictionary[n];if(i!==undefined)m.morphTargetInfluences[i]=v}}
function resize(){const w=cv.clientWidth||720,h=cv.clientHeight||820;renderer.setSize(w,h,false);camera.aspect=w/h;camera.updateProjectionMatrix()}
addEventListener('resize',resize);resize();
let blinkAt=Date.now()+1800,jaw=.02,frames=0,fpsAt=performance.now(),slow=0;window.__fps=0;
function tick(t){requestAnimationFrame(tick);if(!mesh)return;
 const talk=Date.now()<talkingUntil;
 const target=talk?.10+Math.abs(Math.sin(t/110))*.24:.02;jaw+=(target-jaw)*.35;const open=jaw;
 setMorph('jawOpen',open);setMorph('viseme_aa',talk?open*.7:0);
 setMorph('mouthSmileLeft',.18);setMorph('mouthSmileRight',.18);
 const blink=Date.now()>blinkAt?(Date.now()-blinkAt<140?1:0):0;
 if(Date.now()-blinkAt>3000)blinkAt=Date.now()+1600+Math.random()*2200;
 setMorph('eyeBlinkLeft',blink);setMorph('eyeBlinkRight',blink);
 scene.rotation.y=Math.sin(t/2400)*.07;
 scene.position.y=Math.sin(t/900)*.006;
 renderer.render(scene,camera);frames++;const now=performance.now();
 if(now-fpsAt>=1000){window.__fps=Math.round(frames*1000/(now-fpsAt));frames=0;fpsAt=now;
  if(window.__fps<45&&pixelRatio>.7){slow++;if(slow>=2){pixelRatio=Math.max(.7,pixelRatio-.2);renderer.setPixelRatio(pixelRatio);resize();slow=0}}else slow=0}}
requestAnimationFrame(tick);
