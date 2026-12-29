"""Exercise the PPSSPP-only no-plan entry on a disposable emulated memory stick."""
from sweep import root,out
import sys
sys.path.insert(0,str(root/'experiments/media-engine/integration'))
import buttons
buttons.build=root/'build/reserve41'
buttons.out=out/'buttons'
buttons.out.mkdir(exist_ok=True)
buttons.exercise("me")
buttons.exercise("me",True)
