"""Run by edit.sh inside Blender: exports art/<name>.blend to assets/<name>.glb on every save."""

import pathlib

import bpy
from bpy.app.handlers import persistent

ASSETS = pathlib.Path(__file__).resolve().parent.parent / "assets"


@persistent
def export_level(*_):
    if not bpy.data.filepath:
        return
    target = ASSETS / (pathlib.Path(bpy.data.filepath).stem + ".glb")
    bpy.ops.export_scene.gltf(
        filepath=str(target),
        export_format="GLB",
        use_active_scene=True,
        # Objects with the render (camera) icon switched off stay out of the game.
        use_renderable=True,
        export_apply=True,
        export_extras=True,  # where Skein stores the Bevy components
        export_lights=True,
    )
    print(f"exported {target}")


bpy.app.handlers.save_post.append(export_level)

# Refresh the component list if the game happens to be running.
try:
    bpy.ops.wm.fetch_type_registry()
except RuntimeError as error:
    print(f"Using the component list saved in the .blend file ({error})")
