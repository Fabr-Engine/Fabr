local speed = 90

function Start()
  Debug.Log("lua spin start: " .. gameObject.name)
end

function Update()
  transform:Rotate(0, speed * Time.deltaTime, 0)
end
