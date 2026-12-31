chrome.storage.local.get(["port", "token"], d => {
  if (d.port) document.getElementById("port").value = d.port;
  if (d.token) document.getElementById("token").value = d.token;
});
document.getElementById("simpan").onclick = () => {
  const port = Number(document.getElementById("port").value);
  const token = document.getElementById("token").value.trim();
  const ok = document.getElementById("ok");
  if (!Number.isInteger(port) || port < 1 || port > 65535) {
    ok.textContent = "Port wajib angka 1-65535 dari panel SEMAR (tidak ada port bawaan).";
    return;
  }
  if (!token) {
    ok.textContent = "Token ekstensi wajib diisi dari tombol Token Ekstensi Chrome di panel.";
    return;
  }
  chrome.storage.local.set({ port, token },
    () => ok.textContent = "Tersimpan. Ekstensi mulai polling ke 127.0.0.1:" + port + ".");
};
