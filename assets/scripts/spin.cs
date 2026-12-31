using Fabr;

public class Spin : FabrBehaviour
{
    public float speed = 90f;

    public override void Start()
    {
        Debug.Log("cs spin start: " + gameObject.name);
    }

    public override void Update()
    {
        transform.Rotate(0f, speed * Time.deltaTime, 0f);
        GameObject marker = GameObject.Find("Marker");
        if (marker != null)
        {
            marker.transform.Translate(new Vector3(0.5f * Time.deltaTime, 0f, 0f));
        }
    }
}
