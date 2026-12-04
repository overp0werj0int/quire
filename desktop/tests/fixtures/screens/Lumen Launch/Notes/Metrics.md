# Launch metrics

What we watch in the first week. Numbers come from the [[Roadmap]].[^src]

![Activation chart](../attachments/chart.png)

| Measure | Today | Target | Owner |
| --- | ---: | ---: | --- |
| Activation | 31% | 45% | Mara |
| Week 4 retention | 18% | 25% | Jon |
| Sync failures | 0.9% | 0.1% | Priya |

```mermaid
graph LR
  Invite --> Install --> FirstNote --> Daily
  Install --> Gone
```

> [!warning] Freeze
> No new events after 20 December.

> The dashboard is a promise, not a report.

```rust
fn activation(users: &[User]) -> f64 {
    users.iter().filter(|u| u.wrote_twice()).count() as f64 / users.len() as f64
}
```

## Open questions

1. Do trial users count?
2. Which ==week boundary== do we use?

Term
: A user who wrote on two different days.

[^src]: Pulled on 1 December.
