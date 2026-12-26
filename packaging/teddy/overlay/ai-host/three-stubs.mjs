// Build-time stubs: TalkingHead imports FBXLoader/DRACOLoader, but AdiLive
// only loads the meshopt-compressed avatar.glb, so esbuild aliases those two
// addons to this file to keep head.bundle.js smaller/faster to parse.
export class FBXLoader {}
export class DRACOLoader { setDecoderPath() {} }
