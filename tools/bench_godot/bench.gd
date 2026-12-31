extends Node3D

var frame := 0
var warmup := 30
var target := 300
var times: Array[float] = []
var last_usec := 0
var startup_ms := 0.0
var total := 0

func _ready() -> void:
	DisplayServer.window_set_vsync_mode(DisplayServer.VSYNC_DISABLED)
	Engine.max_fps = 0
	var fenv := OS.get_environment("BENCH_FRAMES")
	if fenv != "":
		target = int(fenv)
	var mesh := BoxMesh.new()
	mesh.size = Vector3.ONE
	var mat := StandardMaterial3D.new()
	mat.albedo_color = Color(0.82, 0.80, 0.76)
	mat.metallic = 0.1
	mat.roughness = 0.5
	mesh.material = mat
	var grid := OS.get_environment("BENCH_GRID")
	if grid == "":
		grid = "20x20x25"
	var dims := grid.split("x")
	var nx := int(dims[0])
	var ny := int(dims[1])
	var nz := int(dims[2])
	total = nx * ny * nz
	var root := Node3D.new()
	add_child(root)
	for x in nx:
		for y in ny:
			for z in nz:
				var mi := MeshInstance3D.new()
				mi.mesh = mesh
				mi.position = Vector3((x - (nx - 1) * 0.5) * 1.5, (y - (ny - 1) * 0.5) * 1.5 + 0.5, (z - (nz - 1) * 0.5) * 1.5)
				root.add_child(mi)
	var cam := Camera3D.new()
	cam.fov = 60.0
	cam.far = 400.0
	add_child(cam)
	if total <= 1000:
		cam.look_at_from_position(Vector3(12, 10, 16), Vector3.ZERO, Vector3.UP)
	elif total <= 10000:
		cam.look_at_from_position(Vector3(30, 24, 38), Vector3.ZERO, Vector3.UP)
	else:
		cam.far = 2000.0
		cam.look_at_from_position(Vector3(160, 130, 210), Vector3.ZERO, Vector3.UP)
	cam.current = true
	var light := DirectionalLight3D.new()
	light.rotation_degrees = Vector3(-50, -30, 0)
	light.shadow_enabled = true
	add_child(light)
	last_usec = Time.get_ticks_usec()

func _process(_delta: float) -> void:
	var now := Time.get_ticks_usec()
	frame += 1
	if frame == 1:
		startup_ms = now / 1000.0
	if frame > warmup:
		times.append((now - last_usec) / 1000.0)
	last_usec = now
	if times.size() >= target:
		finish()

func finish() -> void:
	times.sort()
	var n := times.size()
	var sum := 0.0
	for t in times:
		sum += t
	var avg := sum / n
	var p50 := times[int(round(0.5 * (n - 1)))]
	var p95 := times[int(round(0.95 * (n - 1)))]
	var p99 := times[int(round(0.99 * (n - 1)))]
	var rss := 0.0
	var hwm := 0.0
	var f := FileAccess.open("/proc/self/status", FileAccess.READ)
	if f:
		var txt := f.get_as_text()
		for raw in txt.split("\n"):
			var line := raw.replace("\t", " ")
			var parts := line.split(" ", false)
			if parts.size() < 2:
				continue
			if line.begins_with("VmRSS:"):
				rss = float(parts[1]) / 1024.0
			if line.begins_with("VmHWM:"):
				hwm = float(parts[1]) / 1024.0
	print("BENCH player=godot backend=vulkan method=%s frames=%d warmup=%d avg_ms=%.3f p50_ms=%.3f p95_ms=%.3f p99_ms=%.3f min_ms=%.3f max_ms=%.3f fps=%.1f startup_ms=%.1f rss_mb=%.1f peak_rss_mb=%.1f draws=%d" % [str(ProjectSettings.get_setting("rendering/renderer/rendering_method")), n, warmup, avg, p50, p95, p99, times[0], times[n - 1], 1000.0 / avg, startup_ms, rss, hwm, total])
	get_tree().quit()
