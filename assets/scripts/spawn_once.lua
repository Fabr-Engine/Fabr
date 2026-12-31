local spawned = false

function Update()
  if not spawned then
    spawned = true
    local copy = Instantiate(gameObject, Vector3(2.0, 0.0, 0.0))
    if copy then
      copy.name = "Clone"
      Debug.Log("spawned " .. copy.name)
    end
  end
end
