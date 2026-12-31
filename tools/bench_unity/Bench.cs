using System;
using System.Diagnostics;
using System.IO;
using UnityEngine;

public class Bench : MonoBehaviour
{
    const int Warmup = 30;
    int frames = 300;

    double[] times;
    int frame;
    double lastMs;
    double startupMs;
    Stopwatch sw = new Stopwatch();
    int nx, ny, nz, total;
    public Material benchMaterial;

    static string Arg(string name, string fallback)
    {
        string[] args = Environment.GetCommandLineArgs();
        for (int i = 0; i + 1 < args.Length; i++)
        {
            if (args[i] == name) return args[i + 1];
        }
        return fallback;
    }

    void Start()
    {
        Application.runInBackground = true;
        QualitySettings.vSyncCount = 0;
        Application.targetFrameRate = -1;
        string grid = Arg("-benchgrid", "20x20x25");
        frames = int.Parse(Arg("-benchframes", "300"));
        times = new double[frames];
        string[] dims = grid.Split('x');
        nx = int.Parse(dims[0]);
        ny = int.Parse(dims[1]);
        nz = int.Parse(dims[2]);
        total = nx * ny * nz;

        Material material = benchMaterial;
        if (material == null)
        {
            Shader shader = Shader.Find("Universal Render Pipeline/Lit");
            if (shader == null) shader = Shader.Find("Standard");
            material = new Material(shader);
            material.color = new Color(0.82f, 0.80f, 0.76f);
            if (material.HasProperty("_Metallic")) material.SetFloat("_Metallic", 0.1f);
            if (material.HasProperty("_Smoothness")) material.SetFloat("_Smoothness", 0.5f);
            if (material.HasProperty("_Glossiness")) material.SetFloat("_Glossiness", 0.5f);
        }
        UnityEngine.Debug.Log("BENCH_SETUP material=" + material.shader.name + " grid=" + grid);

        for (int x = 0; x < nx; x++)
        for (int y = 0; y < ny; y++)
        for (int z = 0; z < nz; z++)
        {
            var cube = GameObject.CreatePrimitive(PrimitiveType.Cube);
            cube.GetComponent<Renderer>().sharedMaterial = material;
            cube.transform.position = new Vector3(
                (x - (nx - 1) * 0.5f) * 1.5f,
                (y - (ny - 1) * 0.5f) * 1.5f + 0.5f,
                (z - (nz - 1) * 0.5f) * 1.5f);
        }
        var camGo = new GameObject("Camera");
        var cam = camGo.AddComponent<Camera>();
        cam.fieldOfView = 60f;
        cam.farClipPlane = 400f;
        if (total <= 1000) camGo.transform.position = new Vector3(12f, 10f, 16f);
        else if (total <= 10000) camGo.transform.position = new Vector3(30f, 24f, 38f);
        else { cam.farClipPlane = 2000f; camGo.transform.position = new Vector3(160f, 130f, 210f); }
        camGo.transform.LookAt(Vector3.zero);
        var lightGo = new GameObject("Light");
        var light = lightGo.AddComponent<Light>();
        light.type = LightType.Directional;
        light.shadows = LightShadows.Soft;
        lightGo.transform.eulerAngles = new Vector3(50f, -30f, 0f);

        sw.Start();
    }

    void Update()
    {
        double now = sw.Elapsed.TotalMilliseconds;
        if (frame == 0)
        {
            startupMs = Time.realtimeSinceStartup * 1000.0;
        }
        if (frame > Warmup)
        {
            times[frame - Warmup - 1] = now - lastMs;
        }
        lastMs = now;
        frame++;
        if (frame == Warmup + frames + 1)
        {
            Array.Sort(times);
            double sum = 0;
            foreach (double t in times) sum += t;
            double avg = sum / times.Length;
            var proc = Process.GetCurrentProcess();
            UnityEngine.Debug.Log("BENCH player=unity backend=" + SystemInfo.graphicsDeviceType.ToString().ToLower() + " method=urp frames=" + times.Length + " warmup=" + Warmup + " avg_ms=" + avg.ToString("F3") + " p50_ms=" + times[times.Length / 2].ToString("F3") + " p95_ms=" + times[(int)(times.Length * 0.95)].ToString("F3") + " p99_ms=" + times[(int)(times.Length * 0.99)].ToString("F3") + " min_ms=" + times[0].ToString("F3") + " max_ms=" + times[times.Length - 1].ToString("F3") + " fps=" + (1000.0 / avg).ToString("F1") + " startup_ms=" + startupMs.ToString("F1") + " rss_mb=" + (proc.WorkingSet64 / 1048576.0).ToString("F1") + " draws=" + total + " gpu=" + SystemInfo.graphicsDeviceName);
            Application.Quit();
        }
    }
}
