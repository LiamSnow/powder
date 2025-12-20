# Powder
A reactive UI language for the web.

Currently, it is used for [igloo](https://github.com/liamsnow/igloo),
but I hope to expand for more broad appeal in the future.

---

For Igloo only

## Why?
Smart home dashboards need live editing, community elements, and resource efficiency. Existing approaches fail:

**Home Assistant (YAML + Jinja2)**
- _Not a Language_: YAML lacks types and produces obscure errors
- _Context Switching_: Embedding Jinja2 templating is clunky for simple conditionals/loops
- _Limited GUI_: Advanced YAML breaks the GUI editor

**React/SolidJS + npm**
- _Supply Chain Risk_: Requires build tools and arbitrary npm packages on your server
- _Dependency Hell_: Conflicts arise when two elements require different package versions
- _Broken Theming_: Arbitrary HTML/CSS bypasses theme tokens, creating inconsistent UI
- _Insecure_: Plugins have full access to the DOM (can scrape API keys), Local Storage, and network

**Rust + WASM (Single Module)**
- _Hardware Lockout_: Compilation on low-end hardware (ex. Raspberry Pi 3) is impossible ("Out of Memory" or using Swap causes exceptionally slow compilations)
- _High Barrier_: Requires all contributors to know Rust
- _Same Security Risks_: Compiled WASM has the same insecure DOM access as JS

**Rust + WASM (Multi-Module)**
- _Massive Payload_: Each element bundles dependencies (>1MB per element)
- _High Barrier_, _Same Security Risks_

## Powder's Solution
- **Zero build tools**: Text-based, interpreted in browser WASM. Instant updates, runs anywhere.
- **No dependency conflicts**: Controlled standard library, versioned imports
- **Sandboxed by default**: No localStorage, no `fetch()`, no DOM access
- **Themeable**: Elements restricted to primitives (`VStack`, `Card`, `Button`) using theme tokens only
- **Progressive**: GUI generates Powder code and is fully interoperable. Users can gradually adopt Powder for more control.

## Powder vs. Home Assistant
### Example 1

```yaml
template:
  - sensor:
      - name: "Average Indoor Temp"
        unique_id: avg_indoor_temp_12345
        unit_of_measurement: "°F"
        state: >
          {% set temps = states.sensor 
             | selectattr('entity_id', 'in', area_entities('living_room'))
             | selectattr('attributes.device_class', 'eq', 'temperature') 
             | selectattr('attributes.unit_of_measurement', 'eq', '°F')
             | map(attribute='state') 
             | map('float', default=0) 
             | select('gt', 0) 
             | list %}
          {{ (temps | sum / temps | length) | round(1) if temps | length > 0 else 'unknown' }}
```

```rust
let indoor_temp = register(Observe {
    target: Real,
    in_group: 1,
    aggregate: mean,
    where { Unit == "Fahrenheit" }
});
```

### Example 2

```yaml
type: conditional
conditions:
  - condition: numeric_state
    entity: sensor.average_indoor_temp
    above: 75
card:
  type: markdown
  content: >
    {% set temp = states('sensor.average_indoor_temp') | float %}
    **AC Running** - Current temp: {{ temp }}°F
```

```rust
if indoor_temp > 75 {
    Badge("AC Running", color: blue)
}
```

### Example 3

```yaml
type: entities
title: Living Room Lights
entities:
  - type: button
    name: >
      {% set lights = expand('group.living_room_lights') 
         | selectattr('state', 'eq', 'on') 
         | list %}
      {{ 'All Off' if lights | length > 0 else 'All On' }}
    tap_action:
      action: call-service
      service: >
        {% set lights = expand('group.living_room_lights') 
           | selectattr('state', 'eq', 'on') 
           | list %}
        {{ 'light.turn_off' if lights | length > 0 else 'light.turn_on' }}
      service_data:
        entity_id: group.living_room_lights
```

```rust
let all_lights = register(Observe {
    target: Switch,
    in_any_group: [1, 12, 509],
    where: with(Light),
    aggregate: any,
});

Button(
    text: all_lights_on ? "All Off" : "All On",
    on_click: Set(living_filters, Switch, !all_lights_on)
)
```

