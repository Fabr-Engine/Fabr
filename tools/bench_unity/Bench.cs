using System.Diagnostics;
using UnityEngine;

// Unity URP counterpart of tools/bench_godot/bench.gd: same cube grid, camera and light.
// Attach to an empty GameObject in an empty URP scene (or create via editor script); the
// project must be licensed/activated in Unity Hub before batchmode can build it.
public class Bench : MonoBehaviour
{
    const int Warmup = 30;
    const int Frames = 300;
    double[] times = new double[Frames];
    int frame;
    double startupMs;
    Stopwatch sw = new Stopwatch();

    void Start()
    {
        QualitySettings.vSyncCount = 0;
        Application.targetFrameRate = -1;
        var material = new Material(Shader.Find("Universal Render Pipeline/Lit"));
        material.color = new Color(0.82f, 0.80f, 0.76f);
        material.SetFloat("_Metallic", 0.1f);
        material.SetFloat("_Smoothness", 0.5f);
        const int nx = 20, ny = 20, nz = 25;
        for (int x = 0; x < nx; x++)
        for (int y = 0; y < ny; y++)
        for (int z = 0; z < nz; z++)
        {
            var cube = GameObject.CreatePrimitive(PrimitiveType.Cube);
            cube.GetComponent<Renderer>().sharedMaterial = material;
            cube.transform.position = new Vector3((x - (nx - 1) * 0.5f) * 1.5f, (y - (ny - 1) * 0.5f) * 1.5f + 0.5f, (z - (nz - 1) * 0.5f) * 1.5f);
        }
        var cam = new GameObject("Camera").AddComponent<Camera>();
        cam.fieldOfView = 60f;
        cam.farClipPlane = 400f;
        cam.transform.position = new Vector3(30f, 24f, 38f);
        cam.transform.LookAt(Vector3.zero);
        var light = new GameObject("Light").AddComponent<Light>();
        light.type = LightType.Directional;
        light.transform.eulerAngles = new Vector3(50f, -30f, 0f);
        sw.Start();
    }

    void Update()
    {
        double now = sw.Elapsed.TotalMilliseconds;
        if (frame == 0)
        {
            startupMs = now;
        }
        if (frame > Warmup)
        {
            times[frame - Warmup - 1] = now - lastMs;
        }
        lastMs = now;
        frame++;
        if (frame == Warmup + Frames + 1)
        {
            System.Array.Sort(times);
            double sum = 0;
            foreach (double t in times) sum += t;
            double avg = sum / times.Length;
            var proc = System.Diagnostics.Process.GetCurrentProcess();
            System.Console.WriteLine($"BENCH player=unity backend=vulkan frames={times.Length} warmup={Warmup} avg_ms={avg:F3} p50_ms={times[times.Length / 2]:F3} p95_ms={times[(int)(times.Length * 0.95)]:F3} fps={1000.0 / avg:F1} startup_ms={startupMs:F1} rss_mb={proc.WorkingSet64 / 1048576.0:F1}");
            Application.Quit();
        }
    }

    double lastMs;
}
