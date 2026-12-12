const time = document.getElementById('time');
const date = document.getElementById('date');
function tick() {
  const now = new Date();
  time.textContent = now.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' });
  date.textContent = now.toLocaleDateString([], { weekday: 'long', month: 'long', day: 'numeric' });
}
tick();
setInterval(tick, 1000);

// Background photo, kept on this device only.
function applyBackground(image) {
  document.body.style.backgroundImage = image ? `url("${image}")` : '';
  document.body.classList.toggle('photo', Boolean(image));
}
applyBackground(localStorage.getItem('tp-background'));

const file = document.getElementById('file');
document.getElementById('bg').onclick = () => {
  if (localStorage.getItem('tp-background') && confirm('Remove the background photo?')) {
    localStorage.removeItem('tp-background');
    applyBackground(null);
  } else {
    file.click();
  }
};
file.onchange = () => {
  const picked = file.files[0];
  if (!picked || !picked.type.startsWith('image/')) return;
  // Shrink big photos so they fit in local storage (about 5 MB).
  const img = new Image();
  img.onload = () => {
    const scale = Math.min(1, 2560 / img.width);
    const canvas = document.createElement('canvas');
    canvas.width = img.width * scale;
    canvas.height = img.height * scale;
    canvas.getContext('2d').drawImage(img, 0, 0, canvas.width, canvas.height);
    const data = canvas.toDataURL('image/jpeg', 0.85);
    try {
      localStorage.setItem('tp-background', data);
      applyBackground(data);
    } catch {
      alert('That photo is too large. Try a smaller one.');
    }
    URL.revokeObjectURL(img.src);
  };
  img.src = URL.createObjectURL(picked);
};
