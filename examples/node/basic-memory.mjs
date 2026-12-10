const baseUrl = process.env.EPICODE_BASE_URL ?? "http://127.0.0.1:8080/api/v1";
const apiKey = process.env.EPICODE_API_KEY;

if (!apiKey) {
  throw new Error("Set EPICODE_API_KEY before running this example.");
}

async function api(path, body) {
  const response = await fetch(`${baseUrl}${path}`, {
    method: body ? "POST" : "GET",
    headers: {
      "Content-Type": "application/json",
      "X-API-Key": apiKey,
    },
    body: body ? JSON.stringify(body) : undefined,
  });

  const data = await response.json();
  if (!response.ok) {
    throw new Error(JSON.stringify(data));
  }
  return data;
}

const remembered = await api("/remember", {
  content: "Node example stored a deployment memory",
});
console.log("remember:", remembered);

const search = await api("/search", {
  query: "deployment memory",
  limit: 3,
});
console.log("search:", search);

const recall = await api("/recall", {
  query: "What memory did the Node example store?",
  depth: 2,
});
console.log("recall:", recall);
