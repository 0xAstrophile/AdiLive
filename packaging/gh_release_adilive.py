#!/usr/bin/env python3
import base64,json,mimetypes,os,subprocess,sys,urllib.request,urllib.error,urllib.parse
sys.path.insert(0,"/opt/muse/skills/custom-connector-setup/bin")
from dynamic_credentials import add_surrogate_to_request,read_response_body
OWNER,REPO="0xAstrophile","AdiLive"; API=f"https://api.github.com/repos/{OWNER}/{REPO}"; HOSTS=["api.github.com","uploads.github.com"]
LOCAL=os.path.expanduser("~/workspace/adilive"); TAG="v1.4.15"
class NoRedirect(urllib.request.HTTPRedirectHandler):
 def redirect_request(self,*a): raise RuntimeError("redirect refused")
OPENER=urllib.request.build_opener(NoRedirect())
def call(method,url,body=None,raw=None,ctype="application/json"):
 data=raw if raw is not None else (json.dumps(body).encode() if body is not None else None)
 req=urllib.request.Request(url,data=data,method=method)
 req.add_header("Accept","application/vnd.github+json");req.add_header("X-GitHub-Api-Version","2022-11-28");req.add_header("User-Agent","AdiLive-release-helper")
 if data is not None:req.add_header("Content-Type",ctype)
 add_surrogate_to_request(req,"custom.github-adiplay",allowed_hosts=HOSTS)
 try:
  with OPENER.open(req,timeout=600) as r:
   p=read_response_body(r);return r.status,json.loads(p) if p else {}
 except urllib.error.HTTPError as e:
  p=e.read();
  try:return e.code,json.loads(p) if p else {}
  except Exception:return e.code,{"message":p.decode("utf-8","replace")[:500]}
def git(*a,binary=False):
 out=subprocess.run(["git","-C",LOCAL,*a],capture_output=True,check=True).stdout
 return out if binary else out.decode().strip()
s,repo=call("GET",API);print("repo",s,repo.get("full_name"),repo.get("description"));assert s==200,repo
s,ref=call("GET",f"{API}/git/ref/heads/main");assert s==200,ref;remote_main=ref["object"]["sha"];print("remote main",remote_main)
s,commits=call("GET",f"{API}/commits?per_page=20");messages=[c["commit"]["message"].strip() for c in commits]
msg=git("log","-1","--format=%B").strip()
if msg in messages:
 main_sha=remote_main;print("commit already remote")
else:
 entries=[]
 for path in git("ls-tree","-r","--name-only","HEAD").splitlines():
  mode=git("ls-tree","HEAD","--",path).split()[0];content=git("show",f"HEAD:{path}",binary=True)
  s,blob=call("POST",f"{API}/git/blobs",{"content":base64.b64encode(content).decode(),"encoding":"base64"});assert s==201,(path,s,blob)
  entries.append({"path":path,"mode":mode,"type":"blob","sha":blob["sha"]});print("blob",path,len(content))
 s,tree=call("POST",f"{API}/git/trees",{"tree":entries});assert s==201,tree
 fmt="%an%x00%ae%x00%aI%x00%cn%x00%ce%x00%cI";p=git("log","-1",f"--format={fmt}").split("\x00")
 s,commit=call("POST",f"{API}/git/commits",{"message":msg,"tree":tree["sha"],"parents":[remote_main],"author":{"name":p[0],"email":p[1],"date":p[2]},"committer":{"name":p[3],"email":p[4],"date":p[5]}});assert s==201,commit
 main_sha=commit["sha"];s,upd=call("PATCH",f"{API}/git/refs/heads/main",{"sha":main_sha,"force":False});assert s==200,upd;print("main updated",main_sha)
s,tagref=call("GET",f"{API}/git/ref/tags/{TAG}")
if s!=200:
 s,tagobj=call("POST",f"{API}/git/tags",{"tag":TAG,"message":f"AdiLive {TAG}","object":main_sha,"type":"commit","tagger":{"name":"Adi Abdilah","email":"0xAstrophile@users.noreply.github.com"}});assert s==201,tagobj
 s,tagref=call("POST",f"{API}/git/refs",{"ref":f"refs/tags/{TAG}","sha":tagobj["sha"]});assert s==201,tagref;print("tag created",TAG)
else:print("tag exists",TAG)
desc="Lightweight native Rust LIVE studio for Windows: dual canvas, native capture and audio, AI Host hologram, TikTok LIVE via RTMP, verified signed updates."
s,upd=call("PATCH",API,{"description":desc,"homepage":f"https://github.com/{OWNER}/{REPO}/releases"});print("description",s,upd.get("description"))
topics=["rust","egui","eframe","windows","desktop-app","live-streaming","studio","broadcast","capture","audio-mixer","recording","virtual-camera","tiktok-live","rtmp","ai-host","portable","nsis"]
s,upd=call("PUT",f"{API}/topics",{"names":topics});print("topics",s,upd.get("names"))
def release_notes(tag):
 # Prefer a dedicated RELEASE-NOTES-<tag>.md when one exists; otherwise
 # take the matching "## [x.y.z]" section from CHANGELOG.md (the same
 # source .github/workflows/release.yml reads).
 dedicated=os.path.join(LOCAL,f"RELEASE-NOTES-{tag}.md")
 if os.path.exists(dedicated):return open(dedicated,encoding="utf-8").read().strip()
 version=tag.lstrip("v");lines=open(os.path.join(LOCAL,"CHANGELOG.md"),encoding="utf-8").read().splitlines()
 capture=False;buf=[]
 for line in lines:
  if line.startswith("## "):
   if capture:break
   heading=line[3:].strip().strip("[]").split()[0].strip("[]") if line[3:].strip() else ""
   capture=heading.lstrip("v")==version
   continue
  if capture:buf.append(line)
 notes="\n".join(buf).strip()
 assert notes,f"no CHANGELOG.md section for {tag} and no RELEASE-NOTES-{tag}.md"
 return f"# AdiLive {tag}\n\n{notes}"
notes=release_notes(TAG)
s,rel=call("GET",f"{API}/releases/tags/{TAG}")
if s==200:
 rid=rel["id"];s,rel=call("PATCH",f"{API}/releases/{rid}",{"tag_name":TAG,"name":f"AdiLive {TAG}","body":notes,"draft":False,"prerelease":False,"make_latest":"true"})
else:
 s,rel=call("POST",f"{API}/releases",{"tag_name":TAG,"target_commitish":main_sha,"name":f"AdiLive {TAG}","body":notes,"draft":False,"prerelease":False,"make_latest":"true"});assert s==201,rel;rid=rel["id"]
print("release",s,rel.get("html_url"))
dist=os.path.join(LOCAL,"dist");assets=sorted(os.listdir(dist));print("assets",assets)
s,existing=call("GET",f"{API}/releases/{rid}/assets?per_page=100");by={a["name"]:a for a in existing} if s==200 else {}
for name in assets:
 path=os.path.join(dist,name);size=os.path.getsize(path)
 if name in by and by[name]["size"]==size:print("asset ok",name,size);continue
 if name in by:call("DELETE",f"{API}/releases/assets/{by[name]['id']}")
 data=open(path,"rb").read();url=f"https://uploads.github.com/repos/{OWNER}/{REPO}/releases/{rid}/assets?name={urllib.parse.quote(name)}"
 s,up=call("POST",url,raw=data,ctype="application/octet-stream");print("upload",name,size,s,up.get("browser_download_url") or up.get("message"));assert s==201,up
s,latest=call("GET",f"{API}/releases/latest");print("verify latest",latest.get("tag_name"),latest.get("html_url"));print("verify assets",[(a["name"],a["size"]) for a in latest.get("assets",[])])
s,ref=call("GET",f"{API}/git/ref/heads/main");print("verify main",ref["object"]["sha"])
