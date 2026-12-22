//! `Common/TweenNames.h`: the server's names for the easing curves.
//!
//! The lists the client offers hold five names the server does not know. It
//! has the exponential curves as `Expo`, which an embedded transform's
//! entrance calls `Exponential`, and it spells `EaseOutInBack` as
//! `EaseOutIntBack` (`common/tweener.cpp`, 2.3 to 2.5). It answers a name it
//! does not know with `403`: a `MIXER` value then does not change, and a
//! `PLAY` or `LOADBG` puts nothing on the layer.
//!
//! The lists, the rundown files and the settings keep the client's names; a
//! command translates on its way out.

/// The server's name for a curve; any other name as it is.
pub fn server_name(tween: &str) -> &str {
    match tween {
        "EaseInExponential" => "EaseInExpo",
        "EaseOutExponential" => "EaseOutExpo",
        "EaseInOutExponential" => "EaseInOutExpo",
        "EaseOutInExponential" => "EaseOutInExpo",
        "EaseOutInBack" => "EaseOutIntBack",
        _ => tween,
    }
}

#[cfg(test)]
mod tests {
    use super::server_name;

    #[test]
    fn five_curves_have_another_name_on_the_server() {
        assert_eq!(server_name("EaseOutInBack"), "EaseOutIntBack");
        assert_eq!(server_name("EaseInExponential"), "EaseInExpo");
        assert_eq!(server_name("EaseOutExponential"), "EaseOutExpo");
        assert_eq!(server_name("EaseInOutExponential"), "EaseInOutExpo");
        assert_eq!(server_name("EaseOutInExponential"), "EaseOutInExpo");
    }

    #[test]
    fn every_other_name_goes_out_as_it_is() {
        for name in ["Linear", "EaseNone", "EaseInOutBack", "EaseOutInExpo", ""] {
            assert_eq!(server_name(name), name);
        }
    }
}
