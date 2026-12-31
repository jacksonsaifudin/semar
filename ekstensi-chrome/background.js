// Jembatan SEMAR: hanya bicara ke server lokal SEMAR di
// 127.0.0.1 dengan token EKSTENSI terpisah (berlingkup
// /ext/poll + /ext/lapor saja, bukan token panel). Port
// dan token diisi Bos sekali di halaman opsi dari tombol
// "Token Ekstensi Chrome" di panel; tidak ada port/token
// bawaan — belum diisi berarti tidak polling.
async function cfg() {
  const d = await chrome.storage.local.get(["port", "token"]);
  const port = Number(d.port) || 0;
  return { port, token: d.token || "" };
}
async function lapor(hasil) {
  const { port, token } = await cfg();
  if (!port || !token) return;
  await fetch(`http://127.0.0.1:${port}/ext/lapor`, {
    method: "POST",
    headers: { "Content-Type": "application/json", "X-Semar-Token": token },
    body: JSON.stringify({ hasil: String(hasil).slice(0, 4000) })
  }).catch(() => {});
}
async function jalankan(p) {
  if (p.aksi === "daftar_tab") {
    const tabs = await chrome.tabs.query({});
    return tabs.map((t, i) => `${i + 1}. ${t.title || ""} — ${t.url || ""}${t.active ? " (aktif)" : ""}`).join("\n");
  }
  if (p.aksi === "daftar_ekstensi") {
    const all = await chrome.management.getAll();
    return all.filter(e => e.type === "extension")
      .map(e => `${e.name} [${e.id}] ${e.enabled ? "aktif" : "nonaktif"}`).join("\n");
  }
  if (p.aksi === "atur_ekstensi") {
    // Pencocokan PERSEIS saja: ID persis, atau nama persis
    // (tidak peka kapital) yang tunggal. Nama kosong/
    // pendek/ambigu dan ID salah ditolak — tidak pernah
    // substring ke ekstensi pertama.
    const nama = String(p.nama || "").trim();
    const id = String(p.id || "").trim();
    if (!id && nama.length < 2) {
      return "Ekstensi tidak diubah: nama/ID wajib disebut persis.";
    }
    const all = (await chrome.management.getAll()).filter(e => e.type === "extension");
    let cocok;
    if (id) {
      cocok = all.filter(e => e.id === id);
    } else {
      cocok = all.filter(e => e.name.trim().toLowerCase() === nama.toLowerCase());
    }
    if (cocok.length === 0) {
      return `Ekstensi tidak ditemukan persis: ${id || nama}. Sebutkan nama persisnya (lihat daftar ekstensi chrome).`;
    }
    if (cocok.length > 1) {
      return `Nama ekstensi ambigu (${cocok.map(e => e.name).join(", ")}); sebutkan ID persisnya, tidak ada yang diubah.`;
    }
    const target = cocok[0];
    // Ekstensi SEMAR sendiri tidak bisa dimatikan jalur ini.
    if (target.id === chrome.runtime.id && !p.aktif) {
      return "Ekstensi SEMAR Jembatan Chrome tidak dimatikan lewat jalur ini.";
    }
    await chrome.management.setEnabled(target.id, !!p.aktif);
    const sesudah = await chrome.management.get(target.id);
    if (sesudah.enabled !== !!p.aktif) {
      return `Ekstensi ${sesudah.name} tidak terverifikasi ${p.aktif ? "aktif" : "nonaktif"} sesudah diubah.`;
    }
    return `Ekstensi ${sesudah.name} sekarang ${sesudah.enabled ? "aktif" : "nonaktif"} (terverifikasi).`;
  }
  return `Aksi tidak dikenal: ${p.aksi}`;
}
async function poll() {
  const { port, token } = await cfg();
  if (!port || !token) return;
  try {
    const r = await fetch(`http://127.0.0.1:${port}/ext/poll`, {
      method: "POST",
      headers: { "Content-Type": "application/json", "X-Semar-Token": token },
      body: "{}"
    });
    if (!r.ok) return;
    const data = await r.json();
    if (data.perintah) await lapor(await jalankan(data.perintah));
  } catch (e) { /* SEMAR belum jalan; coba lagi poll berikutnya */ }
}
chrome.alarms.create("semar-poll", { periodInMinutes: 0.5 });
chrome.alarms.onAlarm.addListener(poll);
poll();
