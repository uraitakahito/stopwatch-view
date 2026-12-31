# The screen's text in English. The Japanese text is in ../ja/main.ftl under the same names (src/i18n.rs tests that both
# files have the same names). The screen fills in the arguments ({ $name }). Lengths ({ $d } and so on) are already text
# in the screen's language (duration-*).

## Top bar

tab-timeline = Timeline
tab-trends = Trends
chip-repo = repo: { $value }
chip-workflow = workflow: { $value }
chip-result = result: { $value }
all = All
clear-filter = Clear the filter
result-timeline-only = The result filter applies to the timeline only
# One choice in a filter list (its name and count).
choice = { $label } ({ $n })
timeline-period = { $repos } { $repos ->
        [one] repo
       *[other] repos
    } · { $from }–{ $to } ({ $offset })
with-truncated = { $text } · cut at the row limit (the latest part is missing)
with-since = { $text } · records from { $day }
stale = Not refreshed (last read at { $time })

## Window length

span-days = { $d ->
        [one] 1 day
       *[other] { $d } days
    }
span-hours = { $h ->
        [one] 1 hour
       *[other] { $h } hours
    }
span-minutes = { $m ->
        [one] 1 minute
       *[other] { $m } minutes
    }
span-hours-minutes = { $h } h { $m } min

## The four numbers

kpi-runs = Runs in { $span }
kpi-p90-wait = Slowest 10% of waits (p90)
kpi-max-wait = Longest wait
kpi-failures = Failed
runs-count = { $n ->
        [one] { $n } run
       *[other] { $n } runs
    }
long-waits-none = No long waits (1 min or more)
long-waits = { $n } long { $n ->
        [one] wait
       *[other] waits
    } →

## Timeline

failed = Can't read: { $why }
loading = Loading…
no-runs-window = No runs in this window
overview-label = 8 days (drag to move the time window)
badge-one = ! { $longest }
badge-many = ! ×{ $n } · longest { $longest }
see-trends = See this repo in Trends

## Results

result-success = Succeeded
result-failure = Failed
result-timed-out = Timed out
result-startup-failure = Startup failure
result-cancelled = Cancelled
result-skipped = Skipped
result-finished = Finished
result-queued = Queued
result-running = Running
result-not-run = Did not run

## Hover text and the run panel's head

no-title = (no title)
no-branch = (no branch)
attempt-nth = Attempt { $n }
unknown = unknown
still-running = { $d } (running)
run-tooltip = wait { $wait } · length { $length } · { $result }
run-head = { $result } · wait { $wait } · length { $length }
day-tooltip-duration = median { $median } · slowest 10% { $p90 }
day-tooltip-count = { $n ->
        [one] { $n } run
       *[other] { $n } runs
    } · median runner wait { $wait } · { $failures } failed
day-tooltip-open = Click to open this day in the timeline

## Trends

trends-period = { $repos } { $repos ->
        [one] repo
       *[other] repos
    } · { $days } days ({ $from }–{ $to } · { $offset })
trends-period-empty = { $days } days
trends-none = No runs finished in these { $days } days
trends-none-repo = No runs of this repo finished in these { $days } days
trends-none-workflow = No runs of this workflow finished in these { $days } days
trends-legend = line = daily median run time · band = up to the slowest 10% (p90) · hollow dot = under 5 runs that day · dotted = median runner wait · × = failed
cards-less = Back to the top { $n } ▴
cards-more = { $n } more ▾
cards-range = { $first }–{ $last } of { $n } (scroll to move)
change-since = { $change } (vs { $since })
median-wait = runner wait { $d } (median)
wait-label = runner wait

## Run panel

no-attempts = No attempts
open-github = Open on GitHub ↗
jobs-head = jobs ({ $n })
more-items = { $n } more
steps-head = steps of { $job } ({ $how })
steps-run-order = run order
steps-longest = longest first
no-steps = No steps
carried-over = from the previous attempt
wait-of = wait { $d }
tick-hours = { $n }h
tick-minutes = { $n }m
tick-seconds = { $n }s

## Lengths ({ $ss } and { $mm } are two-digit seconds and minutes; English does not use them)

duration-s = { $s }s
duration-ms = { $m }m { $s }s
duration-hm = { $h }h { $m }m

## Why it could not read

error-shape = unexpected answer shape
error-unreachable = can't reach the server
error-status = the server returned { $status }
