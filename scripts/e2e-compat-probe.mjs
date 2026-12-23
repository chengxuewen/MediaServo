// e2e-compat P1 方言探针：legacy(缺字段)→1 / claim2→2 / claim4→4 / claim5→5 / claim99→钳5 / claim0→4101。
// 0.2.0: JWT rides the Sec-WebSocket-Protocol header; first frame is RoomJoin (no PSK/ack).
// 用法: MS_JWT=<jwt> [MS_WS=ws://...] node --experimental-websocket e2e-compat-probe.mjs
const JWT = process.env.MS_JWT || process.exit(2);
const URL = process.env.MS_WS || "ws://127.0.0.1:9800/ws";

async function probe(name, joinPatch) {
  const ws = new WebSocket(URL, JWT);
  const room = "compat-" + name;
  const out = [];
  await new Promise((res) => {
    ws.onopen = () => ws.send(JSON.stringify({ type: "room_join", room_id: room, peer_role: "consumer", ...joinPatch }));
    let done = false;
    const finish = () => { if (!done) { done = true; ws.close(); res(); } };
    ws.onmessage = (ev) => {
      const m = JSON.parse(ev.data);
      out.push(m);
      if (m.type === "room_joined" || (m.type === "error" && m.code !== 0)) finish();
    };
    ws.onerror = finish;
    setTimeout(finish, 4000);
  });
  const joined = out.find((m) => m.type === "room_joined");
  const err = out.find((m) => m.type === "error" && m.code !== 0);
  console.log(
    `${name.padEnd(8)} → ${joined ? "room_joined protocol=" + JSON.stringify(joined.protocol ?? "ABSENT") : err ? "Error " + err.code + " (" + err.message.slice(0, 60) + ")" : "no response"}`
  );
}

await probe("legacy-v1", {});
await probe("v2", { protocol: 2 });
await probe("claim4", { protocol: 4 });
await probe("claim5", { protocol: 5 });
await probe("claim99", { protocol: 99 });
await probe("claim0", { protocol: 0 });
