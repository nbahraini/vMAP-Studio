"""Built-in shape libraries.

All geometry is original vector geometry authored for this project (see the
licensing register in docs/diagram-module-design.md). Icon-style masters are
original inline SVG artwork. Vendor stencil packs are never bundled; users
import their own (VSSX/SVG).
"""
from __future__ import annotations

from vmap.diagram.model import Master

_BASIC = [
    ("Rectangle", "rect", 120.0, 60.0),
    ("Rounded Rectangle", "rounded_rect", 120.0, 60.0),
    ("Ellipse", "ellipse", 110.0, 70.0),
    ("Diamond", "diamond", 110.0, 80.0),
    ("Parallelogram", "parallelogram", 130.0, 60.0),
    ("Hexagon", "hexagon", 130.0, 60.0),
    ("Triangle", "triangle", 100.0, 80.0),
    ("Text Box", "text", 120.0, 40.0),
]

_FLOWCHART = [
    ("Process", "rect", 130.0, 60.0),
    ("Decision", "diamond", 120.0, 80.0),
    ("Terminator", "terminator", 130.0, 50.0),
    ("Document", "document", 120.0, 70.0),
    ("Data", "parallelogram", 130.0, 60.0),
    ("Database", "database", 90.0, 80.0),
    ("Preparation", "hexagon", 140.0, 60.0),
]

# (name, kind, w, h, stroke_width)
_BPMN = [
    ("Start Event", "ellipse", 46.0, 46.0, 1.5),
    ("End Event", "ellipse", 46.0, 46.0, 4.0),
    ("Task", "rounded_rect", 120.0, 70.0, 1.5),
    ("Gateway", "diamond", 58.0, 58.0, 1.5),
    ("Data Object", "document", 70.0, 90.0, 1.5),
    ("Data Store", "database", 90.0, 70.0, 1.5),
    ("Pool", "rect", 520.0, 170.0, 1.5),
    ("Lane", "rect", 520.0, 85.0, 1.0),
    ("Message", "envelope", 95.0, 60.0, 1.5),
    ("Annotation", "note", 105.0, 60.0, 1.5),
]


def _svg(body: str, view_box: str = "0 0 100 80") -> str:
    return (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="{view_box}">'
            f'<g fill="#eef3fa" stroke="#40506b" stroke-width="3">{body}</g></svg>')


_SVG_ART = {
    "uml_class": _svg('<rect x="4" y="4" width="92" height="72"/>'
                      '<line x1="4" y1="28" x2="96" y2="28"/><line x1="4" y1="52" x2="96" y2="52"/>',
                      "0 0 100 80"),
    "actor": _svg('<circle cx="50" cy="14" r="10"/><line x1="50" y1="24" x2="50" y2="52"/>'
                  '<line x1="28" y1="36" x2="72" y2="36"/><line x1="50" y1="52" x2="32" y2="76"/>'
                  '<line x1="50" y1="52" x2="68" y2="76"/>', "0 0 100 80"),
    "component": _svg('<rect x="18" y="10" width="78" height="60"/>'
                      '<rect x="6" y="20" width="18" height="10" fill="#eef3fa"/>'
                      '<rect x="6" y="42" width="18" height="10" fill="#eef3fa"/>', "0 0 100 80"),
    "package": _svg('<path d="M4 22 L38 22 L46 10 L96 10 L96 74 L4 74 Z"/>'
                    '<line x1="4" y1="22" x2="96" y2="22"/>', "0 0 100 80"),
    "server": _svg('<rect x="26" y="4" width="48" height="92"/>'
                   '<line x1="26" y1="34" x2="74" y2="34"/><line x1="26" y1="64" x2="74" y2="64"/>'
                   '<circle cx="34" cy="19" r="3" fill="#40506b"/><circle cx="34" cy="49" r="3" fill="#40506b"/>'
                   '<circle cx="34" cy="79" r="3" fill="#40506b"/>', "0 0 100 100"),
    "router": _svg('<circle cx="50" cy="50" r="44"/>'
                   '<line x1="22" y1="50" x2="78" y2="50"/><line x1="50" y1="22" x2="50" y2="78"/>'
                   '<path d="M70 42 L80 50 L70 58" fill="none"/><path d="M30 42 L20 50 L30 58" fill="none"/>',
                   "0 0 100 100"),
    "switch": _svg('<rect x="4" y="24" width="92" height="34"/>'
                   '<path d="M18 34 L30 34 M26 28 L30 34 L26 40" fill="none"/>'
                   '<path d="M82 48 L70 48 M74 42 L70 48 L74 54" fill="none"/>'
                   '<path d="M18 48 L30 48 M26 42 L30 48 L26 54" fill="none"/>'
                   '<path d="M82 34 L70 34 M74 28 L70 34 L74 40" fill="none"/>', "0 0 100 80"),
    "cloud": _svg('<path d="M30 62 a14 12 0 1 1 4-22 a18 14 0 0 1 32-4 a13 11 0 1 1 6 26 Z"/>',
                  "0 0 100 80"),
    "firewall": _svg('<rect x="8" y="12" width="84" height="58"/>'
                     '<line x1="8" y1="31" x2="92" y2="31"/><line x1="8" y1="50" x2="92" y2="50"/>'
                     '<line x1="36" y1="12" x2="36" y2="31"/><line x1="64" y1="12" x2="64" y2="31"/>'
                     '<line x1="50" y1="31" x2="50" y2="50"/><line x1="36" y1="50" x2="36" y2="70"/>'
                     '<line x1="64" y1="50" x2="64" y2="70"/>', "0 0 100 80"),
    "workstation": _svg('<rect x="10" y="8" width="80" height="50"/>'
                        '<line x1="50" y1="58" x2="50" y2="68"/><line x1="32" y1="70" x2="68" y2="70"/>',
                        "0 0 100 80"),
}

# (name, svg_key, w, h)
_UML_SVG = [("Class", "uml_class", 140.0, 105.0), ("Actor", "actor", 55.0, 95.0),
            ("Component", "component", 120.0, 85.0), ("Package", "package", 125.0, 95.0)]
_UML_KIND = [("Interface", "ellipse", 95.0, 50.0), ("Use Case", "ellipse", 135.0, 62.0),
             ("Object", "rect", 120.0, 52.0), ("Note", "note", 105.0, 70.0)]
# ------------------------------------------------------- engineering (Ph.7)
# Standard functional symbols (IEC/ISA-style glyphs) drawn as original
# geometric SVG in the same house style as the other icon masters.
_ENGINEERING_ART = {
    # Electrical
    "resistor": _svg('<polyline points="4,40 20,40 27,26 39,54 51,26 63,54 70,40 96,40" fill="none"/>'),
    "capacitor": _svg('<line x1="4" y1="40" x2="42" y2="40"/><line x1="58" y1="40" x2="96" y2="40"/>'
                      '<line x1="42" y1="18" x2="42" y2="62"/><line x1="58" y1="18" x2="58" y2="62"/>'),
    "ground": _svg('<line x1="50" y1="6" x2="50" y2="44"/><line x1="26" y1="44" x2="74" y2="44"/>'
                   '<line x1="34" y1="54" x2="66" y2="54"/><line x1="43" y1="64" x2="57" y2="64"/>'),
    "battery": _svg('<line x1="4" y1="40" x2="34" y2="40"/><line x1="66" y1="40" x2="96" y2="40"/>'
                    '<line x1="34" y1="16" x2="34" y2="64"/><line x1="44" y1="28" x2="44" y2="52"/>'
                    '<line x1="56" y1="16" x2="56" y2="64"/><line x1="66" y1="28" x2="66" y2="52"/>'),
    "switch": _svg('<line x1="4" y1="40" x2="30" y2="40"/><line x1="70" y1="40" x2="96" y2="40"/>'
                   '<circle cx="30" cy="40" r="4"/><circle cx="70" cy="40" r="4"/>'
                   '<line x1="30" y1="40" x2="66" y2="18"/>'),
    "lamp": _svg('<line x1="4" y1="40" x2="24" y2="40"/><line x1="76" y1="40" x2="96" y2="40"/>'
                 '<circle cx="50" cy="40" r="26"/><line x1="32" y1="22" x2="68" y2="58"/>'
                 '<line x1="68" y1="22" x2="32" y2="58"/>'),
    "diode": _svg('<line x1="4" y1="40" x2="34" y2="40"/><line x1="66" y1="40" x2="96" y2="40"/>'
                  '<polygon points="34,20 34,60 66,40"/><line x1="66" y1="20" x2="66" y2="60"/>'
                  '<line x1="58" y1="20" x2="66" y2="20"/><line x1="58" y1="60" x2="66" y2="60"/>'),
    "transformer": _svg('<circle cx="38" cy="40" r="24"/><circle cx="62" cy="40" r="24"/>'
                        '<line x1="4" y1="40" x2="14" y2="40"/><line x1="86" y1="40" x2="96" y2="40"/>'),
    "motor": _svg('<circle cx="50" cy="40" r="30"/><polyline points="32,56 32,26 50,44 68,26 68,56" fill="none"/>'
                  '<line x1="4" y1="40" x2="20" y2="40"/><line x1="80" y1="40" x2="96" y2="40"/>'),
    "fuse": _svg('<line x1="4" y1="40" x2="96" y2="40"/><rect x="30" y="28" width="40" height="24"/>'),
    # P&ID
    "pump": _svg('<circle cx="50" cy="34" r="26"/><polygon points="26,74 74,74 50,52"/>'),
    "control_valve": _svg('<polygon points="14,30 14,54 50,42"/><polygon points="86,30 86,54 50,42"/>'
                          '<line x1="50" y1="42" x2="50" y2="16"/><path d="M28 16 A22 10 0 0 1 72 16" fill="none"/>'),
    "gate_valve": _svg('<polygon points="14,28 14,52 50,40"/><polygon points="86,28 86,52 50,40"/>'
                       '<line x1="4" y1="40" x2="14" y2="40"/><line x1="86" y1="40" x2="96" y2="40"/>'),
    "vessel_tank": _svg('<path d="M22 10 L22 62 A28 12 0 0 0 78 62 L78 10" fill="none"/>'
                        '<line x1="22" y1="30" x2="78" y2="30"/>'),
    "heat_exchanger": _svg('<rect x="12" y="18" width="76" height="44"/>'
                           '<polyline points="18,52 32,28 46,52 60,28 74,52 82,40" fill="none"/>'),
    "compressor": _svg('<polygon points="24,18 76,30 76,50 24,62"/><line x1="4" y1="40" x2="24" y2="40"/>'
                       '<line x1="76" y1="40" x2="96" y2="40"/>'),
    "instrument": _svg('<circle cx="50" cy="40" r="30"/><line x1="20" y1="40" x2="80" y2="40"/>'),
    "flow_element": _svg('<line x1="4" y1="56" x2="96" y2="56"/><line x1="38" y1="46" x2="38" y2="66"/>'
                         '<line x1="62" y1="46" x2="62" y2="66"/><line x1="50" y1="46" x2="50" y2="30"/>'
                         '<circle cx="50" cy="18" r="12"/>'),
    "reactor": _svg('<path d="M28 22 L28 58 A22 14 0 0 0 72 58 L72 22 Z"/>'
                    '<line x1="50" y1="6" x2="50" y2="52"/><line x1="38" y1="52" x2="62" y2="52"/>'
                    '<line x1="28" y1="22" x2="72" y2="22"/>'),
    # HVAC
    "fan": _svg('<circle cx="50" cy="40" r="32"/><path d="M50 40 L50 12 A28 28 0 0 1 66 26 Z"/>'
                '<path d="M50 40 L74 54 A28 28 0 0 1 52 68 Z"/><path d="M50 40 L26 54 A28 28 0 0 1 34 14 Z"/>'),
    "cooling_coil": _svg('<rect x="16" y="14" width="68" height="52"/>'
                         '<polyline points="24,54 36,26 48,54 60,26 72,54" fill="none"/>'),
    "heating_coil": _svg('<rect x="16" y="14" width="68" height="52"/><line x1="24" y1="28" x2="76" y2="28"/>'
                         '<line x1="24" y1="40" x2="76" y2="40"/><line x1="24" y1="52" x2="76" y2="52"/>'),
    "damper": _svg('<rect x="16" y="14" width="68" height="52"/><line x1="16" y1="52" x2="84" y2="28"/>'
                   '<line x1="16" y1="40" x2="84" y2="40" stroke-dasharray="5 4"/>'),
    "vav_box": _svg('<rect x="14" y="16" width="72" height="48"/><line x1="14" y1="16" x2="86" y2="64"/>'
                    '<line x1="86" y1="16" x2="14" y2="64"/>'),
    "air_handler": _svg('<rect x="6" y="16" width="88" height="48"/><circle cx="28" cy="40" r="15"/>'
                        '<line x1="28" y1="40" x2="28" y2="25"/><line x1="28" y1="40" x2="41" y2="48"/>'
                        '<line x1="28" y1="40" x2="15" y2="48"/><polyline points="56,54 64,28 72,54 80,28" fill="none"/>'),
    "chiller": _svg('<rect x="10" y="14" width="80" height="52"/><circle cx="34" cy="40" r="16"/>'
                    '<line x1="56" y1="26" x2="84" y2="26"/><line x1="56" y1="40" x2="84" y2="40"/>'
                    '<line x1="56" y1="54" x2="84" y2="54"/>'),
    "thermostat": _svg('<circle cx="50" cy="40" r="28"/><line x1="50" y1="22" x2="50" y2="46"/>'
                       '<circle cx="50" cy="52" r="6"/>'),
    # Floor plan
    "door": _svg('<line x1="16" y1="74" x2="16" y2="14"/><path d="M16 14 A60 60 0 0 1 76 74" fill="none"/>'
                 '<line x1="10" y1="74" x2="90" y2="74"/>'),
    "window": _svg('<rect x="8" y="30" width="84" height="20"/><line x1="8" y1="40" x2="92" y2="40"/>'),
    "stairs": _svg('<rect x="26" y="6" width="48" height="68"/><line x1="26" y1="20" x2="74" y2="20"/>'
                   '<line x1="26" y1="34" x2="74" y2="34"/><line x1="26" y1="48" x2="74" y2="48"/>'
                   '<line x1="26" y1="62" x2="74" y2="62"/><line x1="50" y1="70" x2="50" y2="14"/>'
                   '<polygon points="45,20 55,20 50,10"/>'),
    "toilet": _svg('<rect x="30" y="6" width="40" height="14"/><ellipse cx="50" cy="46" rx="22" ry="26"/>'),
    "sink": _svg('<rect x="18" y="14" width="64" height="52" rx="8"/><ellipse cx="50" cy="40" rx="20" ry="15"/>'
                 '<circle cx="50" cy="22" r="3"/>'),
    "bathtub": _svg('<rect x="12" y="12" width="76" height="56" rx="14"/>'
                    '<rect x="22" y="22" width="56" height="36" rx="10"/>'),
    "bed": _svg('<rect x="14" y="8" width="72" height="64"/><rect x="20" y="12" width="26" height="14"/>'
                '<rect x="54" y="12" width="26" height="14"/><line x1="14" y1="34" x2="86" y2="34"/>'),
    "sofa": _svg('<rect x="10" y="18" width="80" height="46" rx="8"/><rect x="10" y="18" width="80" height="14"/>'
                 '<line x1="37" y1="32" x2="37" y2="64"/><line x1="63" y1="32" x2="63" y2="64"/>'),
    "table": _svg('<rect x="16" y="14" width="68" height="52"/><rect x="26" y="24" width="48" height="32"/>'),
    "kitchen_sink": _svg('<rect x="14" y="16" width="72" height="48"/><rect x="24" y="26" width="22" height="28"/>'
                         '<rect x="54" y="26" width="22" height="28"/>'),
}
_SVG_ART.update(_ENGINEERING_ART)

# ------------------------------------------------------------ rack/SAN (Ph.10)
_RACK_ART = {
    "rack_cabinet": _svg('<rect x="22" y="2" width="56" height="96"/>'
                         '<line x1="22" y1="18" x2="78" y2="18"/><line x1="22" y1="34" x2="78" y2="34"/>'
                         '<line x1="22" y1="50" x2="78" y2="50"/><line x1="22" y1="66" x2="78" y2="66"/>'
                         '<line x1="22" y1="82" x2="78" y2="82"/>', "0 0 100 100"),
    "rack_server": _svg('<rect x="4" y="26" width="92" height="28"/><line x1="4" y1="40" x2="70" y2="40"/>'
                        '<circle cx="82" cy="33" r="3"/><circle cx="82" cy="47" r="3"/>'),
    "patch_panel": _svg('<rect x="4" y="28" width="92" height="24"/>'
                        '<rect x="10" y="34" width="8" height="12"/><rect x="24" y="34" width="8" height="12"/>'
                        '<rect x="38" y="34" width="8" height="12"/><rect x="52" y="34" width="8" height="12"/>'
                        '<rect x="66" y="34" width="8" height="12"/><rect x="80" y="34" width="8" height="12"/>'),
    "ups": _svg('<rect x="8" y="20" width="84" height="40"/>'
                '<polyline points="54,26 40,44 50,44 44,56 64,36 53,36" fill="none"/>'
                '<circle cx="24" cy="40" r="4"/>'),
    "blank_panel": _svg('<rect x="4" y="30" width="92" height="20"/><circle cx="12" cy="40" r="2.5"/>'
                        '<circle cx="88" cy="40" r="2.5"/>'),
    "pdu": _svg('<rect x="38" y="4" width="24" height="92"/>'
                '<rect x="44" y="12" width="12" height="10"/><rect x="44" y="30" width="12" height="10"/>'
                '<rect x="44" y="48" width="12" height="10"/><rect x="44" y="66" width="12" height="10"/>'
                '<rect x="44" y="84" width="12" height="8"/>', "0 0 100 100"),
    "disk_array": _svg('<rect x="10" y="10" width="80" height="60"/>'
                       '<rect x="18" y="18" width="12" height="12"/><rect x="36" y="18" width="12" height="12"/>'
                       '<rect x="54" y="18" width="12" height="12"/><rect x="18" y="38" width="12" height="12"/>'
                       '<rect x="36" y="38" width="12" height="12"/><rect x="54" y="38" width="12" height="12"/>'
                       '<circle cx="80" cy="24" r="3"/><circle cx="80" cy="44" r="3"/>'),
    "tape_library": _svg('<rect x="10" y="8" width="80" height="64"/><circle cx="34" cy="32" r="13"/>'
                         '<circle cx="66" cy="32" r="13"/><line x1="18" y1="58" x2="82" y2="58"/>'
                         '<line x1="18" y1="66" x2="82" y2="66"/>'),
    "tape_drive": _svg('<rect x="14" y="16" width="72" height="48"/><circle cx="50" cy="36" r="12"/>'
                       '<line x1="24" y1="56" x2="76" y2="56"/>'),
    "san_switch": _svg('<rect x="4" y="26" width="92" height="28"/>'
                       '<rect x="10" y="34" width="9" height="12"/><rect x="25" y="34" width="9" height="12"/>'
                       '<rect x="40" y="34" width="9" height="12"/><rect x="55" y="34" width="9" height="12"/>'
                       '<rect x="70" y="34" width="9" height="12"/><circle cx="90" cy="40" r="3"/>'),
    "storage_array": _svg('<rect x="12" y="6" width="76" height="30"/><circle cx="30" cy="21" r="8"/>'
                          '<line x1="46" y1="14" x2="80" y2="14"/><line x1="46" y1="28" x2="80" y2="28"/>'
                          '<rect x="12" y="44" width="76" height="30"/>'
                          '<line x1="20" y1="59" x2="80" y2="59"/>'),
    "nas": _svg('<rect x="20" y="10" width="60" height="60"/><line x1="32" y1="18" x2="32" y2="62"/>'
                '<line x1="46" y1="18" x2="46" y2="62"/><circle cx="66" cy="26" r="4"/>'
                '<line x1="58" y1="52" x2="74" y2="52"/>'),
}
_SVG_ART.update(_RACK_ART)

_RACK = [("Rack Cabinet", "rack_cabinet", 85.0, 150.0), ("Rack Server", "rack_server", 150.0, 45.0),
         ("Patch Panel", "patch_panel", 150.0, 40.0), ("UPS", "ups", 140.0, 60.0),
         ("Blank Panel", "blank_panel", 150.0, 32.0), ("PDU", "pdu", 45.0, 150.0)]
_SAN = [("Disk Array", "disk_array", 125.0, 85.0), ("Tape Library", "tape_library", 125.0, 90.0),
        ("Tape Drive", "tape_drive", 115.0, 65.0), ("SAN Switch", "san_switch", 150.0, 45.0),
        ("Storage Array", "storage_array", 125.0, 95.0), ("NAS", "nas", 95.0, 85.0)]

_ELECTRICAL = [("Resistor", "resistor", 95.0, 55.0), ("Capacitor", "capacitor", 95.0, 55.0),
               ("Ground", "ground", 70.0, 70.0), ("Battery", "battery", 95.0, 55.0),
               ("Switch", "switch", 95.0, 55.0), ("Lamp", "lamp", 80.0, 65.0),
               ("Diode", "diode", 95.0, 55.0), ("Transformer", "transformer", 95.0, 60.0),
               ("Motor", "motor", 85.0, 70.0), ("Fuse", "fuse", 95.0, 50.0)]
_PID = [("Centrifugal Pump", "pump", 85.0, 75.0), ("Control Valve", "control_valve", 95.0, 70.0),
        ("Gate Valve", "gate_valve", 95.0, 60.0), ("Tank", "vessel_tank", 85.0, 75.0),
        ("Heat Exchanger", "heat_exchanger", 100.0, 65.0), ("Compressor", "compressor", 95.0, 60.0),
        ("Instrument", "instrument", 70.0, 70.0), ("Flow Element", "flow_element", 95.0, 65.0),
        ("Reactor", "reactor", 80.0, 80.0)]
_HVAC = [("Fan", "fan", 75.0, 75.0), ("Cooling Coil", "cooling_coil", 90.0, 65.0),
         ("Heating Coil", "heating_coil", 90.0, 65.0), ("Damper", "damper", 90.0, 65.0),
         ("VAV Box", "vav_box", 95.0, 65.0), ("Air Handler", "air_handler", 115.0, 65.0),
         ("Chiller", "chiller", 105.0, 65.0), ("Thermostat", "thermostat", 65.0, 65.0)]
_FLOOR = [("Door", "door", 80.0, 70.0), ("Window", "window", 100.0, 45.0),
          ("Stairs", "stairs", 65.0, 90.0), ("Toilet", "toilet", 60.0, 75.0),
          ("Sink", "sink", 75.0, 65.0), ("Bathtub", "bathtub", 100.0, 65.0),
          ("Bed", "bed", 95.0, 80.0), ("Sofa", "sofa", 100.0, 60.0),
          ("Table", "table", 90.0, 65.0), ("Kitchen Counter", "kitchen_sink", 95.0, 60.0)]

_NETWORK_SVG = [("Server", "server", 75.0, 110.0), ("Router", "router", 90.0, 90.0),
                ("Switch", "switch", 115.0, 62.0), ("Cloud", "cloud", 130.0, 82.0),
                ("Firewall", "firewall", 105.0, 82.0), ("Workstation", "workstation", 110.0, 82.0)]
_ERD_KIND = [("Entity", "rect", 135.0, 55.0), ("Relationship", "diamond", 115.0, 62.0),
             ("Attribute", "ellipse", 98.0, 46.0)]
_ERD_SVG = [("Table", "uml_class", 140.0, 105.0)]

_PALETTES = {"Basic Shapes": ("#dae8fc", "#6c8ebf"),
             "Flowchart": ("#d5e8d4", "#82b366"),
             "BPMN": ("#fff2cc", "#d6b656"),
             "UML": ("#e1d5e7", "#9673a6"),
             "Network": ("#dae8fc", "#6c8ebf"),
             "ERD": ("#f8cecc", "#b85450"),
             "Electrical": ("#fdebd0", "#ca6f1e"),
             "P&ID": ("#d1f2eb", "#148f77"),
             "HVAC": ("#d6eaf8", "#2e86c1"),
             "Floor Plan": ("#eaeded", "#616a6b"),
             "Rack": ("#eaf2f8", "#5d6d7e"),
             "Storage / SAN": ("#f4ecf7", "#7d3c98")}


def builtin_masters() -> list[Master]:
    """The built-in stencil: Basic, Flowchart, BPMN, UML, Network and ERD."""
    masters: list[Master] = []

    def add(category: str, name: str, kind: str, w: float, h: float,
            stroke_width: float = 1.5, svg: str = "") -> None:
        fill, stroke = _PALETTES[category]
        masters.append(Master(
            id=f"builtin-{category}-{name}".replace(" ", "-").lower(),
            name=name, kind=kind, width=w, height=h, fill=fill, stroke=stroke,
            stroke_width=stroke_width, category=category, svg=svg))

    for name, kind, w, h in _BASIC:
        add("Basic Shapes", name, kind, w, h)
    for name, kind, w, h in _FLOWCHART:
        add("Flowchart", name, kind, w, h)
    for name, kind, w, h, sw in _BPMN:
        add("BPMN", name, kind, w, h, sw)
    for name, key, w, h in _UML_SVG:
        add("UML", name, "rect", w, h, svg=_SVG_ART[key])
    for name, kind, w, h in _UML_KIND:
        add("UML", name, kind, w, h)
    for name, key, w, h in _NETWORK_SVG:
        add("Network", name, "rect", w, h, svg=_SVG_ART[key])
    add("Network", "Database", "database", 90.0, 80.0)
    for name, kind, w, h in _ERD_KIND:
        add("ERD", name, kind, w, h)
    for name, key, w, h in _ERD_SVG:
        add("ERD", name, "rect", w, h, svg=_SVG_ART[key])
    for name, key, w, h in _ELECTRICAL:
        add("Electrical", name, "rect", w, h, svg=_SVG_ART[key])
    for name, key, w, h in _PID:
        add("P&ID", name, "rect", w, h, svg=_SVG_ART[key])
    for name, key, w, h in _HVAC:
        add("HVAC", name, "rect", w, h, svg=_SVG_ART[key])
    for name, key, w, h in _FLOOR:
        add("Floor Plan", name, "rect", w, h, svg=_SVG_ART[key])
    add("Floor Plan", "Wall", "rect", 160.0, 14.0)
    for name, key, w, h in _RACK:
        add("Rack", name, "rect", w, h, svg=_SVG_ART[key])
    for name, key, w, h in _SAN:
        add("Storage / SAN", name, "rect", w, h, svg=_SVG_ART[key])
    return masters


def categories(masters: list[Master]) -> list[str]:
    seen: list[str] = []
    for m in masters:
        if m.category not in seen:
            seen.append(m.category)
    return seen
