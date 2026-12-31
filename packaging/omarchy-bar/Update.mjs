export function version(value) {
  if (typeof value !== "string" || !/^[0-9]{1,20}(\.[0-9]{1,20}){2}$/.test(value)) throw Error("version")
  const parts = value.split(".").map(part => part.replace(/^0+(?=\d)/, ""))
  for (const part of parts) {
    if (part.length > 20 || (part.length === 20 && part > "18446744073709551615")) throw Error("version")
  }
  return parts
}

export function newer(latest, installed) {
  for (let i = 0; i < 3; ++i) {
    if (latest[i].length !== installed[i].length) return latest[i].length > installed[i].length
    if (latest[i] !== installed[i]) return latest[i] > installed[i]
  }
  return false
}

export function summary(text, legacy) {
  if (legacy) {
    const lines = text.trim().split("\n")
    if (lines.length < 4 || !lines[0].startsWith("Installed: ") || !lines[1].startsWith("Latest stable: ")
        || !/^Installation: \S/.test(lines[2])) throw Error("summary")
    version(lines[0].slice(11))
    version(lines[1].slice(15))
    if (lines[3] !== "A newer stable release is available."
        && lines[3] !== "This build is at or ahead of the latest stable release.") throw Error("summary")
    return text.trim()
  }
  const result = JSON.parse(text)
  if (!result || Array.isArray(result) || result.schema_version !== 1) throw Error("schema")
  const installed = version(result.installed)
  const latest = version(result.latest)
  if (typeof result.newer !== "boolean" || result.newer !== newer(latest, installed)) throw Error("state")
  if (["store", "standalone", "scoop", "homebrew", "apt", "pacman", "manual"].indexOf(result.route) < 0) throw Error("route")
  if (typeof result.summary !== "string" || result.summary.length < 1 || result.summary.length > 4096) throw Error("summary")
  return result.summary
}

export function unsupportedJson(diagnostic, code) {
  return code === 2 && /^error: (unexpected|unrecognized) (argument|option) ['"]--json['"]/m.test(diagnostic)
}
