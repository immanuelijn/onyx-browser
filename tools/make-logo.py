# Onyx's logo: a black app tile with two gold chevrons, < and >, that almost close into a cut
# stone (an "O"), with a gap at the top and the bottom. The left one is lit, the right one shaded.
# Run from the repo root. ui/icon.png, ui/icon.ico and .github/assets/icon.png are rendered from
# .github/assets/logo.svg.

def P(pts): return " ".join(f"{x:.0f},{y:.0f}" for x, y in pts)

def logo():
    t = 120  # stroke
    left = [(470, 140), (470, 140 + t * 1.05), (300, 330), (300, 694), (470, 884 - t * 1.05), (470, 884), (196, 712), (196, 312)]
    right = [(1024 - x, y) for x, y in left]
    return f'''<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024"><defs>
<linearGradient id="tile" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#1c1c1f"/><stop offset="1" stop-color="#050506"/></linearGradient>
<linearGradient id="gold" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#ffe7a3"/><stop offset=".45" stop-color="#e0ad45"/><stop offset="1" stop-color="#a46d14"/></linearGradient>
<linearGradient id="goldd" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#d9a23c"/><stop offset="1" stop-color="#7d520e"/></linearGradient></defs>
<rect x="32" y="32" width="960" height="960" rx="224" fill="url(#tile)"/>
<rect x="34" y="34" width="956" height="956" rx="222" fill="none" stroke="#fff" stroke-opacity=".09" stroke-width="4"/>
<polygon points="{P(left)}" fill="url(#gold)"/>
<polygon points="{P(right)}" fill="url(#goldd)"/>
</svg>
'''

if __name__ == "__main__":
    open(".github/assets/logo.svg", "w").write(logo())
