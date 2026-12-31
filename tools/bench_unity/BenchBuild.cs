using System.IO;
using UnityEditor;
using UnityEditor.SceneManagement;
using UnityEngine;
using UnityEngine.Rendering;
using UnityEngine.Rendering.Universal;

public static class BenchBuild
{
    public static void SetupAndBuild()
    {
        var rendererData = ScriptableObject.CreateInstance<UniversalRendererData>();
        AssetDatabase.CreateAsset(rendererData, "Assets/BenchRenderer.asset");
        var pipeline = UniversalRenderPipelineAsset.Create(rendererData);
        AssetDatabase.CreateAsset(pipeline, "Assets/BenchURP.asset");
        PlayerSettings.runInBackground = true;
        PlayerSettings.resizableWindow = true;
        GraphicsSettings.defaultRenderPipeline = pipeline;
        QualitySettings.renderPipeline = pipeline;

        Shader lit = Shader.Find("Universal Render Pipeline/Lit");
        var material = new Material(lit);
        material.color = new Color(0.82f, 0.80f, 0.76f);
        material.SetFloat("_Metallic", 0.1f);
        material.SetFloat("_Smoothness", 0.5f);
        AssetDatabase.CreateAsset(material, "Assets/BenchMat.mat");

        var scene = EditorSceneManager.NewScene(NewSceneSetup.EmptyScene, NewSceneMode.Single);
        var go = new GameObject("Bench");
        var bench = go.AddComponent<Bench>();
        bench.benchMaterial = material;
        EditorSceneManager.SaveScene(scene, "Assets/Bench.unity");
        EditorBuildSettings.scenes = new[] { new EditorBuildSettingsScene("Assets/Bench.unity", true) };
        AssetDatabase.SaveAssets();

        string outDir = Path.GetFullPath(Path.Combine(Application.dataPath, "../../unity-build"));
        Directory.CreateDirectory(outDir);
        string outPath = Path.Combine(outDir, "Bench.x86_64");
        var report = BuildPipeline.BuildPlayer(new BuildPlayerOptions
        {
            scenes = new[] { "Assets/Bench.unity" },
            locationPathName = outPath,
            target = BuildTarget.StandaloneLinux64,
            options = BuildOptions.None,
        });
        Debug.Log("BUILD_RESULT result=" + report.summary.result + " errors=" + report.summary.totalErrors + " size_bytes=" + report.summary.totalSize + " time_s=" + report.summary.totalTime.TotalSeconds.ToString("F1"));
        if (report.summary.result != UnityEditor.Build.Reporting.BuildResult.Succeeded)
        {
            EditorApplication.Exit(1);
        }
    }
}
