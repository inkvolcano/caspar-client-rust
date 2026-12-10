#!/usr/bin/env python3
"""Prints every accessible application's tree over AT-SPI (see atspi-tree.sh)."""
import pyatspi
def walk(acc, depth, out):
    try:
        role = acc.getRoleName(); name = acc.name or ''
        st = acc.getState()
        focusable = st.contains(pyatspi.STATE_FOCUSABLE)
    except Exception as e:
        return
    out.append(f"{'  '*depth}{role}: {name!r}{' [focusable]' if focusable else ''}")
    for i in range(acc.childCount):
        walk(acc.getChildAtIndex(i), depth+1, out)
desk = pyatspi.Registry.getDesktop(0)
apps=[desk.getChildAtIndex(i) for i in range(desk.childCount)]
print("apps:", [a.name for a in apps if a])
out=[]
for a in apps:
    if a: walk(a,0,out)
print("\n".join(out))
