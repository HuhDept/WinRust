// name: Weather
// author: chinhung37
// description: shows the local temperature and sky on the bar; finds where you are from your IP address
// permissions: net:wttr.in api.open-meteo.com get.geojs.io api.bigdatacloud.net

// The reading comes from wttr.in every 15 minutes, and from Open-Meteo when wttr.in does not answer. Where you are comes
// from your IP address (get.geojs.io), once a day. None of them needs a key.
// An IP address is often placed a district or a town away, and behind a VPN it is the VPN's: set latitude and longitude
// in the mod's settings (%APPDATA%\WinRust\mods\settings\weather.ini) and the IP is not looked up at all. The settings
// are read every time, so a program that knows better (the Windows location service) may keep the two up to date.
// The name of the place (district and city) comes from BigDataCloud, asked again only when the place changes.
// "Weather: where am I" in the search card (Alt+Space) shows the place and the reading in a box.
//
// Settings:
//   unit       C or F
//   source     wttr or open-meteo: which one is asked first
//   show_city  yes to put the district after the temperature
//   language   the language of the place name: en, zh, ja, de, ...
//   latitude, longitude   a fixed place instead of the IP's, e.g. 25.03 and 121.56

// The bar draws the icon itself, in its theme's colours, so it stays readable on a light and on a dark bar.
// The icon for one of wttr.in's plain weather symbols ("o" sunny, "m" partly cloudy, "mm" cloudy, "=" fog, "/" rain,
// "." showers, "*" snow, "x" sleet, "!" thunder, and their mixes like "*/" or "/!/"). "" when the symbol is unknown.
fn sky_wttr(x, day) {
    if x.contains("!") { "storm" }
    else if x.contains("*") || x.contains("x") { "snow" }
    else if x.contains("/") || x.contains(".") { "rain" }
    else if x == "=" { "fog" }
    else if x == "mm" || x == "mmm" { "cloud" }
    else if x == "m" { if day { "partly" } else { "moon" } }
    else if x == "o" { if day { "sun" } else { "moon" } }
    else { "" }
}

// The icon for a WMO weather code (https://open-meteo.com/en/docs, "WMO Weather interpretation codes").
fn sky_wmo(code, day) {
    if code == 0 { if day { "sun" } else { "moon" } }
    else if code <= 2 { if day { "partly" } else { "moon" } }
    else if code == 3 { "cloud" }
    else if code == 45 || code == 48 { "fog" }
    else if code >= 51 && code <= 67 { "rain" }
    else if code >= 71 && code <= 77 { "snow" }
    else if code >= 80 && code <= 82 { "rain" }
    else if code == 85 || code == 86 { "snow" }
    else if code >= 95 { "storm" }
    else { "" }
}

// The JSON of an https page. Rhai's parse_json knows no "\/" (geojs writes "Asia\/Taipei") and its parse errors cannot be
// caught, so the text is fixed up and checked first.
fn json(url) {
    let s = fetch(url)
    s.replace("\\/", "/")
    if !s.starts_with("{") {
        throw `no JSON from ${url}`
    }
    parse_json(s)
}

// [district, "district, city"] of a position, kept until the position or the language changes. Without an answer the
// names are empty and asked for again the next time: the temperature must not wait for them.
fn area(lat, lon) {
    let lang = setting("language", "en")
    let key = `${lat},${lon},${lang}`
    if load("named", "") != key {
        try {
            let a = json(`https://api.bigdatacloud.net/data/reverse-geocode-client?latitude=${lat}&longitude=${lon}&localityLanguage=${lang}`)
            let near = if a.locality == () { "" } else { a.locality };
            let city = if a.city == () { "" } else { a.city };
            save("near", if near == "" { city } else { near })
            save("area", if near == "" || city == "" || near == city { near + city } else { `${near}, ${city}` })
            save("named", key)
        } catch (err) {
            print(`no place name: ${err}`)
            return ["", ""]
        }
    }
    [load("near", ""), load("area", "")]
}

// [latitude, longitude, district, "district, city"]: the settings' fixed place, else the IP's, looked up again once a day.
fn place() {
    let p = position()
    p + area(p[0], p[1])
}

fn position() {
    let lat = setting("latitude", "")
    let lon = setting("longitude", "")
    if lat != "" && lon != "" {
        return [lat, lon]
    }
    if load("located", "") != today() || load("lat", "") == "" {
        let g = json("https://get.geojs.io/v1/ip/geo.json")
        save("lat", g.latitude)
        save("lon", g.longitude)
        save("located", today())
    }
    [load("lat", ""), load("lon", "")]
}

// wttr.in in one line: "+18°C|.|06:33:51|17:18:10|11:39:56+0800" is the temperature, the sky, sunrise, sunset and the
// time there. Anything else (an error page, "Unknown location") is no reading.
fn from_wttr(p, f) {
    let units = if f { "u" } else { "m" };
    let s = fetch(`https://wttr.in/${p[0]},${p[1]}?format=%t|%x|%S|%s|%T&${units}`)
    let v = s.split("|")
    if v.len() != 5 || !v[0].contains("°") {
        throw "wttr.in: not a reading"
    }
    let t = v[0]
    t.trim()
    if t.starts_with("+") {
        t = t.sub_string(1)
    }
    let now = v[4].sub_string(0, 8)
    let x = v[1]
    x.trim()
    [sky_wttr(x, now >= v[2] && now < v[3]), t]
}

fn from_open_meteo(p, f) {
    let unit = if f { "F" } else { "C" };
    let url = `https://api.open-meteo.com/v1/forecast?latitude=${p[0]}&longitude=${p[1]}&current=temperature_2m,weather_code,is_day&timezone=auto`
    let c = json(if f { url + "&temperature_unit=fahrenheit" } else { url }).current
    let t = parse_float(`${c.temperature_2m}`).round().to_int()
    [sky_wmo(c.weather_code, c.is_day == 1), `${t}°${unit}`]
}

// [icon, "18°C"], with the district after the temperature when the settings ask for it.
fn reading(p) {
    let f = setting("unit", "C").to_upper() == "F"
    let wttr_first = setting("source", "wttr").to_lower() != "open-meteo"
    let r = ()
    try {
        r = if wttr_first { from_wttr(p, f) } else { from_open_meteo(p, f) };
    } catch (err) {
        print(`first source: ${err}`)
        r = if wttr_first { from_open_meteo(p, f) } else { from_wttr(p, f) };
    }
    if setting("show_city", "no").to_lower() == "yes" && p[2] != "" {
        r[1] += ` ${p[2]}`
    }
    r
}

command "Weather: where am I" {
    let p = place()
    let where = if p[3] == "" { `${p[0]}, ${p[1]}` } else { `${p[3]} (${p[0]}, ${p[1]})` };
    say("Weather", where + "\n" + reading(p)[1])
}

widget "Weather" 15.min {
    let icon = ""
    let text = ""
    try {
        let r = reading(place())
        icon = r[0]
        text = r[1]
        save("last_icon", icon)
        save("last_text", text)
    } catch (err) {
        print(`no reading: ${err}`)
        // offline for a moment: keep the last one rather than a warning sign
        icon = load("last_icon", "")
        text = load("last_text", "--°")
    }
    #{ draw: [#{ icon: icon }, text] }
}
