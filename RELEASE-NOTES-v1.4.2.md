# AdiLive v1.4.2

AI Host head rebuilt as a real 3D hologram, close to the reference video.

- Realistic 3D head mesh (Microsoft Rocketbox avatar via interviewflowai/talking-avatar, MIT) rendered with Three.js (MIT), bundled offline
- Dense orange wireframe over a solid hologram surface, blue on gift, pupils, blinking, gentle head motion
- Mouth moves with speech via ARKit/viseme morph targets (jawOpen, viseme_aa)
- No more flat code-drawn oval head
- Performance: morph targets stripped 67 to 8, wireframe mesh replaced by a surface grid shader, pixel ratio capped with adaptive quality, smooth jaw/head motion. Software-render test (SwiftShader, DPR 2): 1.2 fps before, about 22 fps after; a real GPU targets 60 fps.
- Premium overlay: hologram glow, glass comment card, smooth chat/caption/gift animations.
- Teddy branding removed from the UI: button, scene and controls are AI Host; the connector engine stays internal.
