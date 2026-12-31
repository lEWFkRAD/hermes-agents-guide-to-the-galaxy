// The picture service on this machine: makes a picture from words, or from a drawing and words.

function problem(status, message) {
  return Object.assign(new Error(message), { status });
}

/** Gives back `make(fields, image, mask, signal)`, which answers with a PNG. */
export function createPictureService({ serviceUrl, fetchImpl = fetch, timeoutMs = 150_000 }) {
  const base = String(serviceUrl || "").replace(/\/+$/, "");
  return async function make(fields, image, mask, signal) {
    if (!base) throw problem(503, "No picture service is set up");
    let route = "generations";
    let request = { headers: { "content-type": "application/json" }, body: JSON.stringify(fields) };
    if (image) {
      const form = new FormData();
      for (const [name, value] of Object.entries(fields)) form.append(name, String(value));
      form.append("image", new Blob([image], { type: "image/png" }), "sketch.png");
      if (mask) form.append("mask", new Blob([mask], { type: "image/png" }), "spot.png");
      route = "edits";
      request = { body: form };
    }
    const signals = [AbortSignal.timeout(timeoutMs), signal].filter(Boolean);
    let response;
    try {
      response = await fetchImpl(`${base}/v1/images/${route}`, { method: "POST", ...request, signal: AbortSignal.any(signals) });
    } catch (error) {
      if (signal?.aborted) throw error;
      throw problem(502, error?.name === "TimeoutError" ? "The picture took too long" : "The picture service does not answer");
    }
    const answer = await response.json().catch(() => null);
    if (!response.ok) throw problem(response.status === 503 ? 503 : 502, String(answer?.error?.message || "").replace(/\s+/g, " ").trim().slice(0, 160) || "The picture service refused");
    const picture = Buffer.from(answer?.data?.[0]?.b64_json || "", "base64");
    if (picture.length < 100) throw problem(502, "The picture service sent no picture");
    return picture;
  };
}
