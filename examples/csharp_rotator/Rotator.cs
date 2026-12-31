using Fabr;

public class Rotator : FabrBehaviour
{
    public float degreesPerSecond = 90f;

    public override void Awake()
    {
        Debug.Log("csharp_rotator: awake on " + gameObject.name);
    }

    public override void Start()
    {
        MeshRenderer r = gameObject.GetComponent<MeshRenderer>();
        r.color = new Vector3(0.25f, 0.6f, 0.9f);
        r.metallic = 0.5f;
        r.roughness = 0.2f;
    }

    public override void Update()
    {
        transform.Rotate(0f, degreesPerSecond * Time.deltaTime, 0f);
        transform.position = new Vector3(Mathf.Sin(Time.time) * 0.8f, 0.6f, 0f);
    }
}
