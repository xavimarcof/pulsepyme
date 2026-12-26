match name.as_str(){
"icon180.png"=>include_bytes!("icon180.png"),
"icon192.png"=>include_bytes!("icon192.png"),
"icon512.png"=>include_bytes!("icon512.png"),
"screen320x568-2.png"=>include_bytes!("screen320x568-2.png"),
"screen375x667-2.png"=>include_bytes!("screen375x667-2.png"),
"screen414x736-3.png"=>include_bytes!("screen414x736-3.png"),
"screen375x812-3.png"=>include_bytes!("screen375x812-3.png"),
"screen390x844-3.png"=>include_bytes!("screen390x844-3.png"),
"screen393x852-3.png"=>include_bytes!("screen393x852-3.png"),
"screen402x874-3.png"=>include_bytes!("screen402x874-3.png"),
"screen414x896-2.png"=>include_bytes!("screen414x896-2.png"),
"screen414x896-3.png"=>include_bytes!("screen414x896-3.png"),
"screen428x926-3.png"=>include_bytes!("screen428x926-3.png"),
"screen430x932-3.png"=>include_bytes!("screen430x932-3.png"),
"screen440x956-3.png"=>include_bytes!("screen440x956-3.png"),
"screen420x912-3.png"=>include_bytes!("screen420x912-3.png"),
_=>return StatusCode::NOT_FOUND.into_response()
}
