function Start()
  Debug.Log("phys script start")
end

function Update()
  local hit = Physics.Raycast(Vector3(0, 6, 0), Vector3(0, -1, 0), 100)
  if hit then
    Debug.Log("ray sees " .. hit.name)
  end
end

function OnTriggerEnter(other)
  Debug.Log("entered " .. other.name)
end

function OnTriggerExit(other)
  Debug.Log("left " .. other.name)
end
