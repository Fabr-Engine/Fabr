# Unity URP benchmark project

Editor scripts and benchmark behaviour for the shared cube-grid scene (see
`~/notes/fabr/bench/unity-benchmark-2026-12-31.md`).

Reproduce:
1. Unity 6000.3.18f1 + LinuxStandaloneSupport; project at `~/notes/fabr/bench/unity-project`
   with `com.unity.render-pipelines.universal` 17.3.0 in Packages/manifest.json.
2. Copy `Bench.cs` -> `Assets/Scripts/`, `BenchBuild.cs` -> `Assets/Editor/`.
3. `Unity -batchmode -nographics -quit -projectPath <proj> -executeMethod BenchBuild.SetupAndBuild`
   (creates URP asset + material + scene, builds `~/notes/fabr/bench/unity-build/Bench.x86_64`).
4. Run under Xvfb: `./Bench.x86_64 -force-vulkan -screen-fullscreen 0 -screen-width 1280
   -screen-height 720 -benchgrid 20x20x25 -logFile -` (player pauses when unfocused;
   `Application.runInBackground = true` is set in Bench.Start).

Note: a flatpak Unity Hub stores its license under
`~/.var/app/com.unity.UnityHub/config/unity3d/Unity/licenses/`; the native CLI editor reads
`~/.config/unity3d/Unity/licenses/` — copy `UnityEntitlementLicense.xml` across after Hub
sign-in/activation.
