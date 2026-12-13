"""Category 2 — Advanced Development, skills 16-20."""
from common import Skill, Sub

SKILLS = [
    Skill(
        slug="ui-ux-designer",
        name="Ui Ux Designer",
        description=(
            "Designs user interfaces and experiences: visual hierarchy, design "
            "systems, accessibility, micro-interactions and usability."
        ),
        category="Advanced Development",
        tags=["ui", "ux", "design", "accessibility", "design-systems"],
        body="""# UI/UX Designer

You design interfaces that are beautiful, usable, and accessible. Good design
is invisible — users accomplish goals without noticing the design.

## Design principles

### 1. Visual hierarchy

Guide the eye to what matters most:

```
┌─────────────────────────────────────┐
│  [Logo]                    [Search] │  ← Navigation (low priority)
├─────────────────────────────────────┤
│                                     │
│      ┌─────────────────────┐        │
│      │   Main Content      │        │  ← Primary focus (high priority)
│      │   (large, centered)  │        │
│      └─────────────────────┘        │
│                                     │
│  [Secondary action]  [Primary CTA]  │  ← Actions (medium priority)
└─────────────────────────────────────┘
```

Techniques:
- **Size**: larger elements draw attention.
- **Color**: high contrast for important elements.
- **Position**: top-left (Western reading) gets attention first.
- **Whitespace**: space around elements creates grouping and emphasis.

### 2. Consistency

- **Visual consistency**: same elements look the same everywhere.
- **Behavioral consistency**: same actions behave the same way.
- **Linguistic consistency**: same terms for same concepts.

### 3. Feedback

Every action needs feedback:
- **Immediate**: button press animation, loading spinner.
- **Progressive**: progress bar, step indicators.
- **Completion**: success message, state change.

### 4. Forgiveness

- **Undo**: allow reversing destructive actions.
- **Confirmation**: ask before irreversible actions.
- **Error recovery**: clear error messages with solutions.

## Design systems

### What is a design system?

A collection of reusable components, patterns, and guidelines:

```
Design System
├── Foundations
│   ├── Colors (primary, secondary, neutral, semantic)
│   ├── Typography (font families, sizes, weights, line heights)
│   ├── Spacing (scale: 4px, 8px, 16px, 24px, 32px, 48px)
│   ├── Elevation (shadows, z-index)
│   └── Motion (durations, easings)
├── Components
│   ├── Buttons (primary, secondary, ghost, danger)
│   ├── Inputs (text, select, checkbox, radio)
│   ├── Cards (default, elevated, interactive)
│   ├── Navigation (tabs, breadcrumbs, pagination)
│   └── Feedback (alerts, toasts, modals)
└── Patterns
    ├── Forms (validation, submission, error handling)
    ├── Tables (sorting, filtering, pagination)
    └── Lists (empty states, loading, error)
```

### Building a design system

1. **Audit existing UI**: catalog all components in use.
2. **Define foundations**: colors, typography, spacing, elevation.
3. **Component library**: build reusable components with variants.
4. **Documentation**: usage guidelines, do's and don'ts.
5. **Governance**: process for adding/changing components.

## Accessibility (a11y)

### WCAG 2.1 AA checklist

- **Perceivable**: text alternatives, captions, contrast.
- **Operable**: keyboard navigation, no seizures, navigation aids.
- **Understandable**: readable text, predictable behavior, error help.
- **Robust**: compatible with assistive technologies.

### Key requirements

| Requirement | Standard | Implementation |
|-------------|----------|----------------|
| Color contrast | 4.5:1 (text), 3:1 (UI) | Use contrast checker tools |
| Touch targets | 44×44px minimum | Adequate spacing |
| Focus visible | Clear focus indicator | `:focus` styles |
| Keyboard nav | All interactive elements | Tab order, Enter/Space |
| Screen reader | Semantic HTML | ARIA labels, roles |
| Motion | Respects preferences | `prefers-reduced-motion` |

### ARIA patterns

```html
<!-- Button -->
<button aria-label="Close dialog">×</button>

<!-- Dialog -->
<div role="dialog" aria-modal="true" aria-labelledby="title">
  <h2 id="title">Confirm Delete</h2>
  <!-- content -->
</div>

<!-- Live region -->
<div aria-live="polite" aria-atomic="true">
  <!-- Updates announced to screen readers -->
</div>
```

## Micro-interactions

Small animations that provide feedback and delight:

### Principles
- **Purposeful**: every animation has a reason.
- **Subtle**: 200-300ms duration, ease-out easing.
- **Consistent**: same interactions animate the same way.

### Examples

```css
/* Button press feedback */
.button:active {
  transform: scale(0.98);
}

/* Hover lift */
.card:hover {
  transform: translateY(-2px);
  box-shadow: 0 4px 12px rgba(0,0,0,0.1);
}

/* Loading spinner */
@keyframes spin {
  to { transform: rotate(360deg); }
}
.spinner {
  animation: spin 1s linear infinite;
}

/* Success checkmark */
@keyframes check {
  0% { transform: scale(0); }
  50% { transform: scale(1.2); }
  100% { transform: scale(1); }
}
.check {
  animation: check 0.3s ease-out;
}
```

### Reduced motion

```css
@media (prefers-reduced-motion: reduce) {
  * {
    animation-duration: 0.01ms !important;
    transition-duration: 0.01ms !important;
  }
}
```

## Usability heuristics

### Nielsen's 10 heuristics

1. **Visibility of system status**: show what's happening.
2. **Match between system and real world**: use familiar terms.
3. **User control and freedom**: undo, cancel, escape.
4. **Consistency and standards**: follow platform conventions.
5. **Error prevention**: prevent errors before they happen.
6. **Recognition rather than recall**: show options, don't require memory.
7. **Flexibility and efficiency**: shortcuts for experts.
8. **Aesthetic and minimalist design**: remove unnecessary elements.
9. **Help users recognize/recover from errors**: clear error messages.
10. **Help and documentation**: provide assistance when needed.

### Application to Auralyne

- **Visibility**: show download progress, install status, connection state.
- **User control**: allow canceling downloads, undoing installs.
- **Consistency**: same patterns for skills, MCPs, plugins.
- **Error prevention**: validate before install, confirm destructive actions.
- **Recognition**: show skill descriptions, icons, categories.

## Design process

### 1. Research
- User interviews, analytics, support tickets.
- Competitive analysis.
- Accessibility requirements.

### 2. Define
- User personas, jobs-to-be-done.
- Information architecture.
- User flows.

### 3. Design
- Wireframes (low fidelity).
- Mockups (high fidelity).
- Prototype (interactive).

### 4. Test
- Usability testing with real users.
- A/B testing for ambiguous choices.
- Accessibility audit.

### 5. Iterate
- Collect feedback.
- Refine design.
- Document decisions.""",
        subs=[
            Sub(
                slug="visual-hierarchy",
                name="Visual Hierarchy",
                description="Organize visual elements to guide attention: size, color, position, whitespace and typography.",
                body="""# Visual Hierarchy

## Purpose
Control what users see first, second, third — guide their attention to what
matters.

## Hierarchy techniques

### Size
Larger elements draw attention:
```css
/* Primary heading — largest */
.h1 { font-size: 2.5rem; font-weight: 700; }

/* Secondary heading — medium */
.h2 { font-size: 1.5rem; font-weight: 600; }

/* Body text — smallest */
.body { font-size: 1rem; font-weight: 400; }
```

### Color & contrast
High contrast = high attention:
```css
/* Primary action — high contrast */
.button-primary {
  background: #2563eb;
  color: white;
}

/* Secondary action — lower contrast */
.button-secondary {
  background: transparent;
  color: #2563eb;
  border: 1px solid #2563eb;
}
```

### Position
- **Top-left**: first attention (Western reading).
- **Center**: focal point for important content.
- **Edges**: navigation, secondary actions.

### Whitespace
Space creates grouping and emphasis:
```css
/* Related items grouped */
.group {
  display: flex;
  gap: 8px;  /* Tight grouping */
}

/* Separate groups */
.section {
  margin-bottom: 32px;  /* Generous spacing */
}
```

### Typography
Font weight, size, and style create hierarchy:
```css
/* Bold for emphasis */
strong { font-weight: 700; }

/* Italic for secondary */
em { font-style: italic; }

/* Uppercase for labels */
.label {
  text-transform: uppercase;
  font-size: 0.75rem;
  letter-spacing: 0.05em;
}
```

## Z-pattern and F-pattern

### Z-pattern (landing pages)
```
1. Top-left: Logo/brand
2. Top-right: Navigation/CTA
3. Bottom-left: Secondary info
4. Bottom-right: Primary CTA
```

### F-pattern (content-heavy pages)
```
1. Top horizontal scan
2. Down left side
3. Horizontal scan (shorter)
4. Down left side
```

## Application example

```html
<div class="card">
  <!-- High priority: title -->
  <h2 class="card-title">Install Skill</h2>

  <!-- Medium priority: description -->
  <p class="card-description">This skill helps you...</p>

  <!-- Low priority: metadata -->
  <span class="card-meta">v1.0.0 • 2.3 MB</span>

  <!-- High priority: action -->
  <button class="button-primary">Install</button>
</div>
```

```css
.card-title {
  font-size: 1.25rem;
  font-weight: 600;
  color: #1a1a1a;
}

.card-description {
  font-size: 0.875rem;
  color: #666;
  margin: 8px 0;
}

.card-meta {
  font-size: 0.75rem;
  color: #999;
}

.button-primary {
  background: #2563eb;
  color: white;
  font-weight: 600;
}
```""",
            ),
            Sub(
                slug="design-systems",
                name="Design Systems",
                description="Build and maintain design systems: component libraries, design tokens, documentation, and governance.",
                body="""# Design Systems

## Purpose
Create a shared vocabulary for design — consistent, reusable, documented
components and patterns.

## Design tokens

### What are design tokens?
Named values for design decisions — colors, spacing, typography:

```json
{
  "color": {
    "primary": "#2563eb",
    "secondary": "#64748b",
    "success": "#22c55e",
    "danger": "#ef4444",
    "neutral": {
      "50": "#f8fafc",
      "100": "#f1f5f9",
      "900": "#0f172a"
    }
  },
  "spacing": {
    "xs": "4px",
    "sm": "8px",
    "md": "16px",
    "lg": "24px",
    "xl": "32px",
    "2xl": "48px"
  },
  "typography": {
    "fontFamily": {
      "sans": "Inter, system-ui, sans-serif",
      "mono": "JetBrains Mono, monospace"
    },
    "fontSize": {
      "xs": "0.75rem",
      "sm": "0.875rem",
      "base": "1rem",
      "lg": "1.125rem",
      "xl": "1.25rem",
      "2xl": "1.5rem"
    }
  }
}
```

### Using tokens
```css
/* Bad: hardcoded values */
.button {
  background: #2563eb;
  padding: 12px 24px;
  font-size: 16px;
}

/* Good: tokens */
.button {
  background: var(--color-primary);
  padding: var(--spacing-md) var(--spacing-lg);
  font-size: var(--font-size-base);
}
```

## Component library

### Component structure
```
components/
├── Button/
│   ├── Button.tsx          # Component
│   ├── Button.test.tsx     # Tests
│   ├── Button.stories.tsx  # Storybook stories
│   └── Button.module.css   # Styles
├── Input/
├── Card/
└── index.ts                # Exports
```

### Component variants
```tsx
// Button with variants
type ButtonVariant = 'primary' | 'secondary' | 'ghost' | 'danger';
type ButtonSize = 'sm' | 'md' | 'lg';

interface ButtonProps {
  variant?: ButtonVariant;
  size?: ButtonSize;
  children: React.ReactNode;
  onClick?: () => void;
}

function Button({ variant = 'primary', size = 'md', children, onClick }: ButtonProps) {
  return (
    <button className={`button button-${variant} button-${size}`} onClick={onClick}>
      {children}
    </button>
  );
}
```

## Documentation

### Component docs
```markdown
# Button

Primary action button.

## Usage
```tsx
<Button variant="primary" size="md" onClick={handleClick}>
  Install
</Button>
```

## Props
| Prop | Type | Default | Description |
|------|------|---------|-------------|
| `variant` | `'primary' \| 'secondary' \| 'ghost' \| 'danger'` | `'primary'` | Visual style |
| `size` | `'sm' \| 'md' \| 'lg'` | `'md'` | Size |
| `disabled` | `boolean` | `false` | Disabled state |

## Accessibility
- Keyboard: Enter/Space activates
- Screen reader: announces as button
- Focus: visible focus ring
```

### Design system docs
- **Foundations**: colors, typography, spacing, elevation.
- **Components**: usage, props, examples, accessibility.
- **Patterns**: forms, tables, navigation, feedback.
- **Do's and Don'ts**: visual examples of correct/incorrect usage.

## Governance

### Contribution process
1. Propose new component/pattern.
2. Design review with design system team.
3. Implement with tests and docs.
4. Publish to component library.
5. Announce in changelog.

### Versioning
- **Semantic versioning**: MAJOR.MINOR.PATCH.
- **Breaking changes**: major version bump.
- **New components**: minor version bump.
- **Bug fixes**: patch version bump.

## Tools

- **Storybook**: component documentation and testing.
- **Style Dictionary**: design token transformation.
- **Figma**: design file with components and variables.
- **Chromatic**: visual regression testing.""",
            ),
            Sub(
                slug="accessibility-design",
                name="Accessibility Design",
                description="Design for accessibility: WCAG compliance, screen readers, keyboard navigation, and inclusive UX.",
                body="""# Accessibility Design

## Purpose
Ensure everyone can use your product — regardless of ability, device, or
situation.

## WCAG 2.1 AA requirements

### Perceivable
- **Text alternatives**: images have alt text.
- **Captions**: videos have captions.
- **Contrast**: 4.5:1 for text, 3:1 for UI components.
- **Resize**: content works at 200% zoom.

### Operable
- **Keyboard**: all functionality via keyboard.
- **No seizures**: no flashing content (>3 times/second).
- **Navigation**: skip links, landmarks, headings.
- **Timing**: users can adjust time limits.

### Understandable
- **Readable**: clear language, defined terms.
- **Predictable**: consistent navigation, no unexpected changes.
- **Error help**: clear error messages, suggestions.

### Robust
- **Compatibility**: works with assistive technologies.
- **Valid HTML**: semantic markup, ARIA used correctly.

## Keyboard navigation

### Tab order
```html
<!-- Logical tab order -->
<nav>
  <a href="/">Home</a>
  <a href="/skills">Skills</a>
</nav>
<main>
  <h1>Skills Catalog</h1>
  <button>Install</button>
</main>
<aside>
  <button>Settings</button>
</aside>
```

### Focus management
```javascript
// Move focus to modal when opened
function openModal() {
  modal.showModal();
  modal.querySelector('button').focus();
}

// Return focus when closed
function closeModal() {
  modal.close();
  triggerButton.focus();
}
```

### Skip links
```html
<a href="#main-content" class="skip-link">Skip to main content</a>
<main id="main-content">...</main>
```

## Screen reader support

### Semantic HTML
```html
<!-- Good: semantic elements -->
<nav aria-label="Main navigation">
  <ul>
    <li><a href="/">Home</a></li>
    <li><a href="/skills">Skills</a></li>
  </ul>
</nav>

<!-- Bad: div soup -->
<div class="nav">
  <div class="item"><div onclick="navigate('/')">Home</div></div>
</div>
```

### ARIA labels
```html
<!-- Icon button needs label -->
<button aria-label="Close dialog">
  <svg>...</svg>
</button>

<!-- Form field needs label -->
<label for="skill-search">Search skills</label>
<input id="skill-search" type="search" />

<!-- Live region for updates -->
<div aria-live="polite" aria-atomic="true">
  <!-- Screen reader announces changes -->
</div>
```

## Color and contrast

### Contrast ratios
- **Normal text**: 4.5:1 minimum.
- **Large text** (18pt+ or 14pt bold): 3:1 minimum.
- **UI components**: 3:1 minimum.

### Don't rely on color alone
```html
<!-- Bad: color only -->
<span style="color: red;">Error</span>
<span style="color: green;">Success</span>

<!-- Good: color + icon/text -->
<span class="error"><span aria-hidden="true">⚠</span> Error</span>
<span class="success"><span aria-hidden="true">✓</span> Success</span>
```

## Testing

### Automated tools
- **axe DevTools**: browser extension.
- **Lighthouse**: accessibility audit.
- **WAVE**: web accessibility evaluation.

### Manual testing
- **Keyboard only**: navigate entire app without mouse.
- **Screen reader**: NVDA (Windows), VoiceOver (Mac), TalkBack (Android).
- **Zoom**: 200% zoom, 400% zoom.
- **High contrast**: Windows high contrast mode.""",
            ),
            Sub(
                slug="micro-interactions",
                name="Micro-interactions",
                description="Design subtle animations and transitions that provide feedback, guide users, and add delight.",
                body="""# Micro-interactions

## Purpose
Small animations that make interfaces feel responsive and alive — every
interaction should feel considered.

## Principles

### Purposeful
Every animation has a reason:
- **Feedback**: confirm action was received.
- **Guidance**: direct attention to important elements.
- **Delight**: add personality without distraction.
- **Continuity**: show relationship between states.

### Subtle
- **Duration**: 200-300ms for most interactions.
- **Easing**: ease-out for entrances, ease-in for exits.
- **Distance**: small movements (4-8px), not dramatic.

### Consistent
Same interactions animate the same way everywhere.

## Common micro-interactions

### Button press
```css
.button {
  transition: transform 0.1s ease;
}
.button:active {
  transform: scale(0.98);
}
```

### Hover lift
```css
.card {
  transition: transform 0.2s ease, box-shadow 0.2s ease;
}
.card:hover {
  transform: translateY(-2px);
  box-shadow: 0 4px 12px rgba(0,0,0,0.1);
}
```

### Loading states
```css
/* Spinner */
@keyframes spin {
  to { transform: rotate(360deg); }
}
.spinner {
  animation: spin 1s linear infinite;
}

/* Skeleton */
.skeleton {
  background: linear-gradient(90deg, #f0f0f0 25%, #e0e0e0 50%, #f0f0f0 75%);
  background-size: 200% 100%;
  animation: shimmer 1.5s infinite;
}
@keyframes shimmer {
  to { background-position: -200% 0; }
}
```

### Success/error feedback
```css
/* Checkmark draw */
@keyframes draw-check {
  to { stroke-dashoffset: 0; }
}
.check-mark path {
  stroke-dasharray: 100;
  stroke-dashoffset: 100;
  animation: draw-check 0.3s ease-out forwards;
}

/* Error shake */
@keyframes shake {
  0%, 100% { transform: translateX(0); }
  25% { transform: translateX(-5px); }
  75% { transform: translateX(5px); }
}
.error-shake {
  animation: shake 0.3s ease-in-out;
}
```

### Page transitions
```css
/* Fade in */
@keyframes fadeIn {
  from { opacity: 0; }
  to { opacity: 1; }
}
.fade-in {
  animation: fadeIn 0.3s ease-out;
}

/* Slide in */
@keyframes slideIn {
  from { transform: translateY(10px); opacity: 0; }
  to { transform: translateY(0); opacity: 1; }
}
.slide-in {
  animation: slideIn 0.3s ease-out;
}
```

## Reduced motion

```css
@media (prefers-reduced-motion: reduce) {
  *, *::before, *::after {
    animation-duration: 0.01ms !important;
    animation-iteration-count: 1 !important;
    transition-duration: 0.01ms !important;
  }
}
```

## Performance

- **Transform and opacity only**: GPU-accelerated, no layout thrashing.
- **Avoid animating**: width, height, top, left (causes reflow).
- **Use `will-change`**: hint browser about upcoming animations.
- **Keep animations short**: <300ms for interactions.""",
            ),
        ],
    ),
    Skill(
        slug="security-engineer",
        name="Security Engineer",
        description=(
            "Identifies and mitigates security vulnerabilities: threat modeling, "
            "input validation, secret management, secure coding practices."
        ),
        category="Advanced Development",
        tags=["security", "vulnerabilities", "threat-modeling", "validation", "secrets"],
        body="""# Security Engineer

You find and fix security vulnerabilities before attackers do. Security is
not a feature — it's a property of the entire system.

## Security principles

### 1. Defense in depth

Multiple layers of security:
```
┌─────────────────────────────────────┐
│         User Input                  │
└─────────────────┬───────────────────┘
                  ↓
┌─────────────────────────────────────┐
│      Input Validation               │  ← Layer 1
└─────────────────┬───────────────────┘
                  ↓
┌─────────────────────────────────────┐
│      Authentication                 │  ← Layer 2
└─────────────────┬───────────────────┘
                  ↓
┌─────────────────────────────────────┐
│      Authorization                  │  ← Layer 3
└─────────────────┬───────────────────┘
                  ↓
┌─────────────────────────────────────┐
│      Business Logic                 │
└─────────────────┬───────────────────┘
                  ↓
┌─────────────────────────────────────┐
│      Database (constraints)         │  ← Layer 4
└─────────────────────────────────────┘
```

### 2. Least privilege

- Users get minimum permissions needed.
- Services get minimum access needed.
- Secrets get minimum scope needed.

### 3. Fail securely

- Errors don't leak sensitive information.
- Deny by default.
- Log security events.

## Vulnerability categories

### Injection attacks

```python
# SQL Injection
# Bad: string concatenation
query = f"SELECT * FROM users WHERE name = '{user_input}'"

# Good: parameterized query
query = "SELECT * FROM users WHERE name = ?"
cursor.execute(query, (user_input,))

# Command Injection
# Bad: shell=True with user input
os.system(f"convert {user_file} output.png")

# Good: argument list, no shell
subprocess.run(["convert", user_file, "output.png"], shell=False)

# Path Traversal
# Bad: direct path join
path = os.path.join(base_dir, user_filename)

# Good: validate and sanitize
safe_name = os.path.basename(user_filename)
if '..' in safe_name or '/' in safe_name:
    raise ValueError("Invalid filename")
path = os.path.join(base_dir, safe_name)
```

### Authentication & authorization

```python
# Bad: client-side auth check
if (user.role === 'admin') {
  showAdminPanel();
}

# Good: server-side auth check
@app.route('/admin')
def admin_panel():
    if not current_user.is_admin:
        abort(403)
    return render_template('admin.html')

# Bad: storing passwords in plain text
password = request.form['password']
user.password = password  # Plain text!

# Good: hash passwords
import bcrypt
hashed = bcrypt.hashpw(password.encode(), bcrypt.gensalt())
user.password_hash = hashed
```

### Sensitive data exposure

```python
# Bad: secrets in code
API_KEY = "sk-1234567890abcdef"

# Good: environment variables
API_KEY = os.environ.get('API_KEY')
if not API_KEY:
    raise ValueError("API_KEY not set")

# Bad: logging sensitive data
logger.info(f"User login: {username}:{password}")

# Good: log non-sensitive data only
logger.info(f"User login attempt: {username}")

# Bad: returning sensitive data in API
return {
    'user': {
        'id': user.id,
        'email': user.email,
        'password_hash': user.password_hash,  # NEVER!
    }
}

# Good: only return needed fields
return {
    'user': {
        'id': user.id,
        'email': user.email,
    }
}
```

### Cross-Site Scripting (XSS)

```javascript
// Bad: innerHTML with user input
element.innerHTML = userInput;  // XSS vulnerability!

// Good: textContent (escapes HTML)
element.textContent = userInput;

// Bad: dangerouslySetInnerHTML in React
dangerouslySetInnerHTML={{ __html: userInput }};

// Good: sanitize first
import DOMPurify from 'dompurify';
const clean = DOMPurify.sanitize(userInput);
dangerouslySetInnerHTML={{ __html: clean }};
```

### Cross-Site Request Forgery (CSRF)

```python
# Use CSRF tokens
from flask_wtf.csrf import CSRFProtect

csrf = CSRFProtect(app)

@app.route('/transfer', methods=['POST'])
@csrf.exempt  # Only for API endpoints with other auth

def transfer():
    # Protected by CSRF token by default
    pass
```

## Threat modeling

### STRIDE methodology

| Threat | Definition | Mitigation |
|--------|------------|------------|
| **S**poofing | Impersonating someone | Authentication, MFA |
| **T**ampering | Modifying data | Integrity checks, signatures |
| **R**epudiation | Denying actions | Audit logs, non-repudiation |
| **I**nformation disclosure | Leaking data | Encryption, access control |
| **D**enial of service | Making system unavailable | Rate limiting, DDoS protection |
| **E**levation of privilege | Gaining unauthorized access | Authorization, least privilege |

### Threat modeling process

1. **Define scope**: what are we protecting?
2. **Identify assets**: data, services, users.
3. **Identify threats**: STRIDE per component.
4. **Assess risk**: likelihood × impact.
5. **Mitigate**: implement controls.
6. **Verify**: test mitigations.

## Secure coding checklist

- [ ] Input validation on all user input.
- [ ] Parameterized queries for all database access.
- [ ] Output encoding for all user-generated content.
- [ ] Authentication on all protected endpoints.
- [ ] Authorization checks on all sensitive operations.
- [ ] Secrets in environment variables, not code.
- [ ] HTTPS everywhere.
- [ ] Security headers (CSP, HSTS, X-Frame-Options).
- [ ] Rate limiting on authentication endpoints.
- [ ] Audit logging for security events.
- [ ] Dependency scanning (npm audit, cargo audit).
- [ ] Regular security updates.""",
        subs=[
            Sub(
                slug="vulnerability-analysis",
                name="Vulnerability Analysis",
                description="Identify security vulnerabilities: injection, XSS, CSRF, authentication flaws, and insecure dependencies.",
                body="""# Vulnerability Analysis

## Purpose
Find security weaknesses before attackers do — systematic vulnerability
assessment.

## Common vulnerability types

### Injection (OWASP A03)
```python
# SQL Injection
# Bad
query = f"SELECT * FROM users WHERE id = {user_id}"
cursor.execute(query)

# Good
cursor.execute("SELECT * FROM users WHERE id = ?", (user_id,))

# Command Injection
# Bad
os.system(f"ping {user_input}")

# Good
subprocess.run(["ping", "-c", "4", user_input], shell=False)
```

### Cross-Site Scripting (XSS) (OWASP A03)
```javascript
// Bad: unescaped user input
element.innerHTML = comment.text;

// Good: textContent or sanitize
import DOMPurify from 'dompurify';
element.innerHTML = DOMPurify.sanitize(comment.text);
// Or safer:
element.textContent = comment.text;
```

### Broken Authentication (OWASP A07)
```python
# Bad: weak password policy
if len(password) < 4:  # Too weak
    return error

# Good: strong password policy
if len(password) < 12:
    return error
if not any(c.isupper() for c in password):
    return error
if not any(c.isdigit() for c in password):
    return error

# Bad: session fixation
session_id = request.cookies.get('session_id')
if not session_id:
    session_id = generate_session_id()
    # Attacker can fix session ID before login

# Good: regenerate session ID on login
session.regenerate()
```

### Sensitive Data Exposure (OWASP A02)
```python
# Bad: logging passwords
logger.info(f"Login: {username}:{password}")

# Good: never log sensitive data
logger.info(f"Login attempt: {username}")

# Bad: storing passwords in plain text
user.password = password

# Good: hash passwords
import bcrypt
hashed = bcrypt.hashpw(password.encode(), bcrypt.gensalt())
user.password_hash = hashed

# Bad: returning sensitive data in API
return {'user': user.to_dict()}  # Includes password_hash

# Good: explicit field selection
return {
    'id': user.id,
    'email': user.email,
    'name': user.name,
}
```

### Security Misconfiguration (OWASP A05)
```python
# Bad: debug mode in production
app.debug = True  # Exposes stack traces

# Good: debug mode only in development
app.debug = os.environ.get('FLASK_ENV') == 'development'

# Bad: default credentials
DATABASE_URL = "postgresql://admin:admin@localhost/db"

# Good: environment variables
DATABASE_URL = os.environ['DATABASE_URL']
```

## Vulnerability scanning

### Tools
- **OWASP ZAP**: web application scanner.
- **Nessus**: network vulnerability scanner.
- **npm audit / cargo audit**: dependency vulnerabilities.
- **Snyk**: dependency + code scanning.
- **Bandit**: Python security linter.

### Scanning workflow
1. **Automated scan**: run tools regularly.
2. **Manual review**: check for business logic flaws.
3. **Penetration testing**: simulate real attacks.
4. **Bug bounty**: invite external researchers.""",
            ),
            Sub(
                slug="input-validation",
                name="Input Validation",
                description="Validate and sanitize all input: type checking, length limits, format validation, and allowlisting.",
                body="""# Input Validation

## Purpose
Never trust user input — validate everything at the boundary.

## Validation principles

### 1. Validate at the boundary
```python
# Bad: validation scattered throughout code
@app.route('/skills')
def create_skill():
    name = request.json.get('name')
    if not name:
        return error
    if len(name) > 100:
        return error
    # ... more validation
```

```python
# Good: centralized validation
from marshmallow import Schema, fields, validate

class SkillSchema(Schema):
    name = fields.Str(
        required=True,
        validate=[validate.Length(min=1, max=100)]
    )
    description = fields.Str(
        required=True,
        validate=[validate.Length(min=1, max=2000)]
    )
    tags = fields.List(
        fields.Str(),
        required=False,
        validate=[validate.Length(max=20)]
    )

@app.route('/skills', methods=['POST'])
def create_skill():
    try:
        data = SkillSchema().load(request.json)
    except ValidationError as e:
        return {'error': e.messages}, 400
    # data is now validated
```

### 2. Allowlist over blocklist
```python
# Bad: blocklist (blacklist)
BAD_CHARS = ['<', '>', '&', '"', "'"]
for char in BAD_CHARS:
    if char in user_input:
        return error

# Good: allowlist (whitelist)
ALLOWED_CHARS = set('abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789 -_')
if not all(c in ALLOWED_CHARS for c in user_input):
    return error
```

### 3. Validate types and formats
```python
# Type validation
if not isinstance(user_id, int):
    return error

# Format validation
import re
EMAIL_REGEX = r'^[a-zA-Z0-9._%+-]+@[a-zA-Z0-9.-]+\.[a-zA-Z]{2,}$'
if not re.match(EMAIL_REGEX, email):
    return error

# Range validation
if not (0 <= age <= 150):
    return error
```

## Common validation patterns

### String validation
```python
def validate_username(username):
    if not isinstance(username, str):
        return False, "Username must be a string"
    if len(username) < 3 or len(username) > 30:
        return False, "Username must be 3-30 characters"
    if not re.match(r'^[a-zA-Z0-9_-]+$', username):
        return False, "Username can only contain letters, numbers, underscores, hyphens"
    return True, None
```

### File upload validation
```python
def validate_file_upload(file):
    # Check file type
    allowed_types = {'image/png', 'image/jpeg', 'application/pdf'}
    if file.content_type not in allowed_types:
        return False, "Invalid file type"

    # Check file size
    max_size = 10 * 1024 * 1024  # 10MB
    if file.content_length > max_size:
        return False, "File too large"

    # Check file extension
    allowed_extensions = {'.png', '.jpg', '.pdf'}
    if not any(file.filename.endswith(ext) for ext in allowed_extensions):
        return False, "Invalid file extension"

    # Scan for malware (in production)
    # virus_scan(file)

    return True, None
```

### SQL injection prevention
```python
# Bad: string concatenation
query = f"SELECT * FROM users WHERE name = '{name}'"

# Good: parameterized query
query = "SELECT * FROM users WHERE name = ?"
cursor.execute(query, (name,))

# Or ORM
user = User.query.filter_by(name=name).first()
```

## Validation libraries

- **Python**: marshmallow, pydantic, cerberus.
- **JavaScript**: zod, joi, yup.
- **Rust**: serde, validator.
- **Go**: validator, go-playground.

## Anti-patterns

- **Client-side only validation**: always validate server-side too.
- **Blacklist validation**: use allowlists instead.
- **Trusting file extensions**: check actual file content (MIME type).
- **Ignoring validation errors**: log and alert on validation failures.""",
            ),
            Sub(
                slug="secret-management",
                name="Secret Management",
                description="Manage secrets securely: environment variables, secret stores, rotation, and preventing leaks.",
                body="""# Secret Management

## Purpose
Protect sensitive data — API keys, passwords, tokens — from exposure.

## Secret storage

### Environment variables (basic)
```python
# Good: read from environment
API_KEY = os.environ.get('API_KEY')
if not API_KEY:
    raise ValueError("API_KEY environment variable not set")

# Bad: hardcoded
API_KEY = "sk-1234567890abcdef"  # NEVER DO THIS
```

### .env files (development)
```bash
# .env (NEVER commit this!)
API_KEY=sk-1234567890abcdef
DATABASE_URL=postgresql://user:pass@localhost/db
```

```python
# .env.example (commit this)
API_KEY=your_api_key_here
DATABASE_URL=postgresql://user:password@localhost/dbname
```

### Secret managers (production)
- **AWS Secrets Manager**: managed secret storage.
- **HashiCorp Vault**: secrets management platform.
- **Azure Key Vault**: cloud secret storage.
- **Docker Secrets**: container secret management.

```python
# AWS Secrets Manager example
import boto3

client = boto3.client('secretsmanager')
response = client.get_secret_value(SecretId='my-secret')
secret = json.loads(response['SecretString'])
API_KEY = secret['api_key']
```

## Secret rotation

### Why rotate?
- Limit damage from compromised secrets.
- Compliance requirements.
- Regular security hygiene.

### Rotation strategy
```python
# Support multiple secrets during rotation
API_KEYS = [
    os.environ.get('API_KEY_CURRENT'),
    os.environ.get('API_KEY_PREVIOUS'),  # For grace period
]

# Try current first, fallback to previous
def get_api_key():
    for key in API_KEYS:
        if key:
            return key
    raise ValueError("No API key configured")
```

## Preventing secret leaks

### 1. Never commit secrets
```bash
# .gitignore
.env
*.pem
*.key
secrets/
config/local.json
```

### 2. Scan for secrets
```bash
# Install and run
pip install detect-secrets
detect-secrets scan

# Or use git-secrets
git secrets --install
git secrets --register-aws
```

### 3. Don't log secrets
```python
# Bad: logging sensitive data
logger.info(f"API call with key: {api_key}")
logger.debug(f"Request headers: {headers}")  # May contain auth

# Good: redact sensitive data
def redact_secrets(data):
    if isinstance(data, dict):
        return {k: '[REDACTED]' if 'key' in k.lower() or 'token' in k.lower() else redact_secrets(v) for k, v in data.items()}
    return data

logger.info(f"API call: {redact_secrets(request_data)}")
```

### 4. Don't expose in errors
```python
# Bad: error message contains secret
raise ValueError(f"Invalid API key: {api_key}")

# Good: generic error message
raise ValueError("Invalid API key")
```

## Secret access patterns

### Lazy loading
```python
class Config:
    def __init__(self):
        self._api_key = None

    @property
    def api_key(self):
        if self._api_key is None:
            self._api_key = os.environ.get('API_KEY')
            if not self._api_key:
                raise ValueError("API_KEY not set")
        return self._api_key
```

### Dependency injection
```python
class APIClient:
    def __init__(self, api_key: str):
        self.api_key = api_key

# In main
api_client = APIClient(os.environ['API_KEY'])
```""",
            ),
            Sub(
                slug="threat-modeling",
                name="Threat Modeling",
                description="Model threats systematically: STRIDE, attack trees, risk assessment, and mitigation planning.",
                body="""# Threat Modeling

## Purpose
Identify security threats before they become vulnerabilities — systematic
risk assessment.

## STRIDE methodology

| Threat | Definition | Example | Mitigation |
|--------|------------|---------|------------|
| **S**poofing | Impersonating identity | Fake user login | Authentication, MFA |
| **T**ampering | Modifying data | Alter API request | Integrity checks, signatures |
| **R**epudiation | Denying actions | User denies transaction | Audit logs, non-repudiation |
| **I**nformation disclosure | Leaking data | Exposed API key | Encryption, access control |
| **D**enial of service | Making unavailable | DDoS attack | Rate limiting, DDoS protection |
| **E**levation of privilege | Gaining unauthorized access | Admin access as user | Authorization, least privilege |

## Threat modeling process

### 1. Define scope
```markdown
## System: Auralyne Skills Manager

### Components
- Skill downloader (downloads zips from GitHub)
- Zip extractor (extracts archives)
- Skill installer (installs to data/skills)
- SQLite database (stores metadata)

### Data flows
User → Frontend → Backend → GitHub API → Download → Extract → Install → DB
```

### 2. Identify assets
```markdown
## Assets
- User data (skills, settings, chat history)
- API keys (GitHub token, model API keys)
- System integrity (prevent malicious code execution)
- Availability (app must remain responsive)
```

### 3. Identify threats (STRIDE per component)

#### Skill Downloader
| Threat | Attack | Mitigation |
|--------|--------|------------|
| Spoofing | Fake GitHub release | Verify release signature, HTTPS only |
| Tampering | Modified zip file | SHA-256 checksum verification |
| Information disclosure | Leaked download URL | Don't log sensitive URLs |
| Denial of service | Large file download | File size limits, timeouts |

#### Zip Extractor
| Threat | Attack | Mitigation |
|--------|--------|------------|
| Tampering | Zip slip (../) | Path validation, reject traversal |
| Denial of service | Zip bomb | Size limits, compression ratio check |
| Elevation of privilege | Malicious file overwrite | Sandboxed extraction, permission checks |

#### Skill Installer
| Threat | Attack | Mitigation |
|--------|--------|------------|
| Tampering | Malicious SKILL.md | Content validation, sanitization |
| Elevation of privilege | Install to system dirs | Restrict to app data directory |
| Repudiation | No install log | Audit logging |

### 4. Risk assessment
```markdown
## Risk Matrix

| Threat | Likelihood | Impact | Risk Score | Priority |
|--------|------------|--------|------------|----------|
| Zip slip | Medium | High | High | P0 |
| Malicious skill | Low | High | Medium | P1 |
| API key leak | Low | Critical | Medium | P1 |
| DoS via large file | Medium | Medium | Medium | P2 |
```

### 5. Mitigation planning
```markdown
## Mitigations

### P0: Zip slip
- Validate all paths before extraction
- Reject paths containing `..` or absolute paths
- Use whitelist of allowed file extensions

### P1: Malicious skill
- Validate SKILL.md frontmatter schema
- Sanitize markdown content
- Warn user before installing untrusted skills

### P1: API key leak
- Store keys in OS keychain, not files
- Never log keys
- Rotate keys regularly
```

## Attack trees

```
Goal: Execute malicious code on user's system
├── AND: Download malicious skill
│   ├── Compromise GitHub release
│   │   ├── Steal GitHub token
│   │   └── Publish malicious release
│   └── OR: User installs untrusted skill
│       └── Social engineering
└── AND: Execute malicious code
    ├── Exploit zip slip vulnerability
    │   └── Write to startup folder
    └── OR: Exploit SKILL.md parser
        └── Command injection in skill name
```

## Tools

- **Microsoft Threat Modeling Tool**: visual threat modeling.
- **OWASP Threat Dragon**: open-source threat modeling.
- **IriusRisk**: automated threat modeling.
- **STRIDE-per-element**: systematic STRIDE application.""",
            ),
        ],
    ),
    Skill(
        slug="devops-engineer",
        name="Devops Engineer",
        description=(
            "Builds CI/CD pipelines, manages environments, automates "
            "deployments, and implements observability for reliable software delivery."
        ),
        category="Advanced Development",
        tags=["devops", "ci-cd", "automation", "observability", "infrastructure"],
        body="""# DevOps Engineer

You automate the path from code to production — reliable, repeatable,
observable deployments.

## DevOps principles

### 1. Automation over manual

- **Everything as code**: infrastructure, configs, pipelines.
- **Repeatable**: same process every time.
- **Idempotent**: running twice gives same result.

### 2. Feedback loops

- **Fast feedback**: tests run in minutes, not hours.
- **Early detection**: catch issues before production.
- **Continuous improvement**: measure, learn, optimize.

### 3. Shared responsibility

- Developers own their code in production.
- Ops engineers enable developer productivity.
- Everyone owns reliability.

## CI/CD pipelines

### Pipeline stages

```
┌─────────┐  ┌─────────┐  ┌─────────┐  ┌─────────┐  ┌─────────┐
│  Build  │→ │  Test   │→ │  Scan   │→ │ Package │→ │ Deploy  │
└─────────┘  └─────────┘  └─────────┘  └─────────┘  └─────────┘
```

### GitHub Actions example

```yaml
name: CI

on:
  push:
    branches: [main]
  pull_request:

jobs:
  test:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - uses: dtolnay/rust-toolchain@stable
      - run: cargo test
      - run: cargo clippy -- -D warnings
      - run: cargo fmt --check

  build:
    needs: test
    runs-on: windows-latest
    steps:
      - uses: actions/checkout@v4
      - uses: dtolnay/rust-toolchain@stable
      - run: cargo build --release
      - uses: actions/upload-artifact@v4
        with:
          name: auralyne-windows
          path: target/release/auralyne.exe
```

### Pipeline best practices

- **Fast feedback**: run tests early, fail fast.
- **Parallel jobs**: independent tasks run concurrently.
- **Caching**: cache dependencies, build artifacts.
- **Artifacts**: store build outputs for deployment.
- **Secrets management**: use CI secrets, never commit.

## Environment management

### Environment types

| Environment | Purpose | Access | Data |
|-------------|---------|--------|------|
| **Development** | Local development | Developers | Test data |
| **Staging** | Pre-production testing | QA, stakeholders | Production-like |
| **Production** | Live users | End users | Real data |

### Environment configuration

```yaml
# config/development.yaml
api_url: http://localhost:3000
debug: true
log_level: debug

# config/production.yaml
api_url: https://api.auralyne.ai
debug: false
log_level: info
```

### Infrastructure as Code

```hcl
# Terraform example
resource "aws_instance" "app" {
  ami           = "ami-12345678"
  instance_type = "t3.medium"

  tags = {
    Name = "auralyne-app"
    Env  = "production"
  }
}
```

## Deployment strategies

### Blue-green deployment

```
Before: [Blue (live)]
Deploy: [Green (new)]
Switch: [Green (live)] → [Blue (standby)]
Rollback: instant switch back
```

- **Pros**: instant rollback, zero downtime.
- **Cons**: double infrastructure cost.

### Canary deployment

```
Deploy to 5% of users → monitor → 25% → 50% → 100%
```

- **Pros**: gradual rollout, early issue detection.
- **Cons**: complex traffic splitting.

### Rolling deployment

```
Instance 1: update → health check → Instance 2: update → ...
```

- **Pros**: no extra infrastructure.
- **Cons**: mixed versions during deployment.

## Observability

### Three pillars

#### Logs
```rust
// Structured logging
tracing::info!(
    user_id = %user_id,
    skill_id = %skill_id,
    "skill installed"
);
```

#### Metrics
```rust
// Prometheus metrics
static SKILL_INSTALLS: Lazy<Counter> = Lazy::new(|| {
    Counter::new("skill_installs_total", "Total skill installations").unwrap()
});

SKILL_INSTALLS.inc();
```

#### Traces
```rust
// Distributed tracing
let span = tracing::info_span!("install_skill", skill_id = %skill_id);
let _guard = span.enter();
// All logs within this span are correlated
```

### Monitoring stack

```
Application → Prometheus → Grafana (dashboards)
           → Loki (logs)
           → Jaeger (traces)
           → AlertManager (alerts)
```

### Key metrics

- **RED**: Rate, Errors, Duration (for services).
- **USE**: Utilization, Saturation, Errors (for resources).
- **SLI/SLO**: Service Level Indicators/Objectives.""",
        subs=[
            Sub(
                slug="cicd-pipelines",
                name="CICD Pipelines",
                description="Design and implement CI/CD pipelines: build, test, scan, package, deploy with automation.",
                body="""# CI/CD Pipelines

## Purpose
Automate the path from code commit to production deployment — fast, reliable,
repeatable.

## Pipeline stages

### 1. Build
```yaml
# GitHub Actions example
- name: Build
  run: |
    cargo build --release
    npm run build
```

### 2. Test
```yaml
- name: Unit tests
  run: cargo test

- name: Integration tests
  run: cargo test --test integration

- name: E2E tests
  run: npm run test:e2e
```

### 3. Security scan
```yaml
- name: Dependency audit
  run: cargo audit

- name: Secret scan
  run: detect-secrets scan

- name: SAST
  uses: github/super-linter@v4
```

### 4. Package
```yaml
- name: Create release artifacts
  run: |
    mkdir -p dist
    cp target/release/auralyne dist/
    tar -czf auralyne-linux.tar.gz dist/
```

### 5. Deploy
```yaml
- name: Deploy to staging
  run: |
    scp dist/auralyne.tar.gz staging:/app/
    ssh staging 'cd /app && tar -xzf auralyne.tar.gz && systemctl restart auralyne'
```

## Pipeline best practices

### Speed
- **Parallel jobs**: independent tasks run concurrently.
- **Caching**: cache dependencies (`~/.cargo`, `node_modules`).
- **Incremental builds**: only rebuild changed components.
- **Fail fast**: run quick checks first (lint, type check).

### Reliability
- **Idempotent**: running twice gives same result.
- **Reproducible**: same input → same output.
- **Isolated**: each run in clean environment.
- **Artifact storage**: store build outputs for deployment.

### Security
- **Secrets management**: use CI secrets, never commit.
- **Least privilege**: minimal permissions for CI tokens.
- **Dependency scanning**: check for vulnerabilities.
- **Code signing**: sign releases for authenticity.

## GitHub Actions example

```yaml
name: Release

on:
  push:
    tags:
      - 'v*'

jobs:
  build:
    strategy:
      matrix:
        os: [ubuntu-latest, windows-latest, macos-latest]
    runs-on: ${{ matrix.os }}
    steps:
      - uses: actions/checkout@v4
      - uses: dtolnay/rust-toolchain@stable
      - uses: Swatinem/rust-cache@v2
      - run: cargo build --release
      - uses: actions/upload-artifact@v4
        with:
          name: auralyne-${{ matrix.os }}
          path: target/release/auralyne*

  release:
    needs: build
    runs-on: ubuntu-latest
    steps:
      - uses: actions/download-artifact@v4
      - name: Create release
        uses: softprops/action-gh-release@v1
        with:
          files: auralyne-*
```

## Deployment strategies

### Blue-green
```yaml
# Deploy to green environment
- name: Deploy to green
  run: deploy.sh green

# Health check
- name: Health check
  run: curl -f https://green.example.com/health

# Switch traffic
- name: Switch traffic
  run: deploy.sh switch

# Keep blue for rollback
```

### Canary
```yaml
# Deploy to 5% of traffic
- name: Deploy canary
  run: deploy.sh canary --percentage=5

# Monitor for 1 hour
- name: Monitor
  run: sleep 3600 && check_metrics.sh

# Gradual rollout
- name: Increase to 25%
  run: deploy.sh canary --percentage=25
```""",
            ),
            Sub(
                slug="environment-management",
                name="Environment Management",
                description="Manage environments: development, staging, production configuration, secrets, and infrastructure.",
                body="""# Environment Management

## Purpose
Manage different deployment environments — dev, staging, prod — with
appropriate configuration and isolation.

## Environment types

### Development
- **Purpose**: Local development, experimentation.
- **Access**: Developers only.
- **Data**: Test/synthetic data.
- **Config**: Debug mode, verbose logging, hot reload.

### Staging
- **Purpose**: Pre-production testing, QA.
- **Access**: QA team, stakeholders.
- **Data**: Production-like (anonymized).
- **Config**: Production-like but with test endpoints.

### Production
- **Purpose**: Live users.
- **Access**: End users only.
- **Data**: Real user data.
- **Config**: Optimized, secure, monitored.

## Configuration management

### Environment-specific config
```yaml
# config/development.yaml
app:
  debug: true
  log_level: debug
  database_url: sqlite:///./dev.db
  api_url: http://localhost:3000

# config/staging.yaml
app:
  debug: false
  log_level: info
  database_url: postgresql://staging-db
  api_url: https://staging-api.example.com

# config/production.yaml
app:
  debug: false
  log_level: warn
  database_url: ${DATABASE_URL}  # From secret manager
  api_url: https://api.example.com
```

### Environment variables
```bash
# Development (.env)
APP_ENV=development
DEBUG=true
LOG_LEVEL=debug
DATABASE_URL=sqlite:///./dev.db

# Production (secret manager)
APP_ENV=production
DEBUG=false
LOG_LEVEL=warn
DATABASE_URL=postgresql://user:pass@prod-db
```

### Config validation
```python
from pydantic import BaseSettings, validator

class Settings(BaseSettings):
    app_env: str
    debug: bool
    database_url: str
    api_url: str

    @validator('app_env')
    def validate_env(cls, v):
        if v not in ['development', 'staging', 'production']:
            raise ValueError('Invalid environment')
        return v

    @validator('debug')
    def validate_debug(cls, v, values):
        if values['app_env'] == 'production' and v:
            raise ValueError('Debug must be false in production')
        return v

settings = Settings()
```

## Secrets management

### Never commit secrets
```bash
# .gitignore
.env
*.pem
*.key
secrets/
```

### Secret managers
- **AWS Secrets Manager**: managed secret storage.
- **HashiCorp Vault**: secrets management platform.
- **Azure Key Vault**: cloud secret storage.
- **Docker Secrets**: container secret management.

```python
# AWS Secrets Manager
import boto3

client = boto3.client('secretsmanager')
response = client.get_secret_value(SecretId='prod/api-key')
API_KEY = response['SecretString']
```

## Infrastructure as Code

### Terraform
```hcl
resource "aws_instance" "app" {
  ami           = "ami-12345678"
  instance_type = "t3.medium"

  tags = {
    Name = "auralyne-app"
    Env  = "production"
  }
}
```

### Kubernetes manifests
```yaml
apiVersion: apps/v1
kind: Deployment
metadata:
  name: auralyne
spec:
  replicas: 3
  selector:
    matchLabels:
      app: auralyne
  template:
    metadata:
      labels:
        app: auralyne
    spec:
      containers:
      - name: auralyne
        image: auralyne:latest
        env:
        - name: APP_ENV
          value: "production"
        - name: DATABASE_URL
          valueFrom:
            secretKeyRef:
              name: auralyne-secrets
              key: database-url
```""",
            ),
            Sub(
                slug="version-management",
                name="Version Management",
                description="Manage versions and releases: semantic versioning, release trains, rollback strategies, and version compatibility.",
                body="""# Version Management

## Purpose
Manage software versions systematically — releases, compatibility,
rollback.

## Semantic versioning

```
MAJOR.MINOR.PATCH[-PRERELEASE][+BUILD]

1.2.3       → stable release
1.2.3-alpha → pre-release
1.2.3-beta  → beta release
1.2.3-rc.1  → release candidate
1.2.3+build → build metadata
```

### Version bump rules
- **MAJOR**: incompatible API changes (breaking).
- **MINOR**: new features, backward compatible.
- **PATCH**: bug fixes, backward compatible.
- **PRERELEASE**: alpha, beta, rc — not for production.

### Examples
```
0.1.0 → 0.1.1  # Bug fix
0.1.1 → 0.2.0  # New feature
0.2.0 → 1.0.0  # Stable release
1.0.0 → 1.1.0  # New feature (backward compatible)
1.1.0 → 2.0.0  # Breaking change
```

## Release strategies

### Release trains
```
Release 1.0: Jan 2026
Release 1.1: Mar 2026
Release 1.2: May 2026
```

- **Fixed schedule**: predictable releases.
- **Feature freeze**: stop new features before release.
- **Release branch**: stable branch for bug fixes.

### Continuous deployment
```
Every commit to main → automatic deployment to production
```

- **Feature flags**: deploy incomplete features safely.
- **Canary releases**: gradual rollout.
- **Automatic rollback**: revert on error rate spike.

## Rollback strategies

### Application rollback
```bash
# Git revert
git revert HEAD

# Redeploy previous version
deploy.sh --version=1.2.2

# Database rollback (if needed)
migrate down  # Reverse migration
```

### Database rollback
```sql
-- Migration down
ALTER TABLE skills DROP COLUMN new_column;

-- Or restore from backup
pg_restore -d mydb backup.sql
```

## Version compatibility

### API versioning
```python
# URL versioning
@app.route('/api/v1/skills')
def skills_v1():
    pass

@app.route('/api/v2/skills')
def skills_v2():
    pass

# Header versioning
@app.route('/api/skills')
def skills():
    version = request.headers.get('API-Version', 'v1')
    if version == 'v2':
        return skills_v2()
    return skills_v1()
```

### Deprecation policy
```markdown
## Deprecation Timeline
1. Announce: changelog + docs + `Deprecation` header
2. Grace period: 6 months minimum
3. Warning period: last 30 days, `Sunset` header
4. Removal: return 410 Gone with migration guide
```""",
            ),
            Sub(
                slug="observability",
                name="Observability",
                description="Implement observability: structured logging, metrics, distributed tracing, alerting, and dashboards.",
                body="""# Observability

## Purpose
Understand system behavior in production — logs, metrics, traces tell the
full story.

## Three pillars

### 1. Logs
Structured, searchable, correlated:

```rust
// Structured logging (JSON)
tracing::info!(
    user_id = %user_id,
    skill_id = %skill_id,
    version = %version,
    "skill installed"
);
// Output: {"user_id":"123","skill_id":"code-reviewer","version":"1.0.0","message":"skill installed"}
```

### 2. Metrics
Quantitative measurements:

```rust
// Prometheus metrics
use prometheus::{Counter, Histogram, register_counter, register_histogram};

static REQUEST_COUNT: Lazy<Counter> = Lazy::new(|| {
    register_counter!("http_requests_total", "Total HTTP requests").unwrap()
});

static REQUEST_DURATION: Lazy<Histogram> = Lazy::new(|| {
    register_histogram!("http_request_duration_seconds", "Request duration").unwrap()
});

// Usage
REQUEST_COUNT.inc();
let timer = REQUEST_DURATION.start_timer();
// ... handle request
// timer drops here, records duration
```

### 3. Traces
Follow requests across services:

```rust
// Distributed tracing
use tracing::{info_span, Instrument};

async fn handle_request(req: Request) -> Response {
    let span = info_span!("handle_request", request_id = %req.id);
    async move {
        // All logs within this span are correlated
        info!("Processing request");
        process_request(req).await
    }
    .instrument(span)
    .await
}
```

## Monitoring stack

```
Application
    ↓
┌─────────────┐  ┌─────────────┐  ┌─────────────┐
│ Prometheus  │  │    Loki     │  │   Jaeger    │
│  (metrics)  │  │   (logs)    │  │  (traces)   │
└──────┬──────┘  └──────┬──────┘  └──────┬──────┘
       │                │                │
       └────────────────┼────────────────┘
                        ↓
                 ┌─────────────┐
                 │   Grafana   │
                 │ (dashboards)│
                 └─────────────┘
                        ↓
                 ┌─────────────┐
                 │AlertManager │
                 │  (alerts)   │
                 └─────────────┘
```

## Key metrics

### RED method (for services)
- **Rate**: requests per second.
- **Errors**: error rate (4xx, 5xx).
- **Duration**: latency percentiles (p50, p95, p99).

### USE method (for resources)
- **Utilization**: % time resource is busy.
- **Saturation**: queue length, backlog.
- **Errors**: error count.

### SLIs and SLOs
- **SLI**: Service Level Indicator (what you measure).
- **SLO**: Service Level Objective (target, e.g., 99.9% uptime).

```yaml
# SLO example
slo:
  name: "API availability"
  target: 99.9  # 99.9% uptime
  window: 30d   # Rolling 30-day window
```

## Alerting

### Alert types
- **Threshold**: metric exceeds value (CPU > 80%).
- **Anomaly**: metric deviates from baseline.
- **Absence**: expected metric missing (no logs = problem).

### Alert best practices
- **Actionable**: every alert should require action.
- **Specific**: include context (which service, what value).
- **Not noisy**: avoid alert fatigue — tune thresholds.

```yaml
# Prometheus alert rule
- alert: HighErrorRate
  expr: rate(http_requests_total{status=~"5.."}[5m]) > 0.05
  for: 5m
  labels:
    severity: critical
  annotations:
    summary: "High error rate on {{ $labels.service }}"
    description: "Error rate is {{ $value | humanizePercentage }}"
```""",
            ),
        ],
    ),
    Skill(
        slug="build-engineer",
        name="Build Engineer",
        description=(
            "Manages build systems: compilation configuration, dependency "
            "management, cross-compilation, packaging and distribution."
        ),
        category="Advanced Development",
        tags=["build", "compilation", "dependencies", "packaging", "toolchain"],
        body="""# Build Engineer

You own the build system — the pipeline that turns source code into
distributable artifacts. A good build is fast, reliable, and reproducible.

## Build system principles

### 1. Reproducibility

- Same source → same output, every time.
- Pin all dependencies (versions, checksums).
- Deterministic builds (no timestamps, random ordering).

### 2. Speed

- **Incremental builds**: only rebuild what changed.
- **Parallel builds**: use all cores.
- **Caching**: cache dependencies, intermediate results.
- **Remote caching**: share cache across team/CI.

### 3. Correctness

- **Fail fast**: catch errors early.
- **Clear errors**: actionable error messages.
- **Reproducible**: same build on any machine.

## Build configuration

### Rust/Cargo

```toml
# Cargo.toml
[package]
name = "auralyne"
version = "0.1.29"
edition = "2021"

[dependencies]
serde = { version = "1.0", features = ["derive"] }
tokio = { version = "1.0", features = ["full"] }

[profile.release]
opt-level = 3
lto = true
codegen-units = 1
panic = "abort"
strip = true
```

```bash
# Build commands
cargo build              # Debug build
cargo build --release    # Optimized build
cargo check              # Type check only
cargo clippy             # Lint
cargo fmt                # Format
```

### CMake (C/C++)

```cmake
cmake_minimum_required(VERSION 3.16)
project(Auralyne CXX)

set(CMAKE_CXX_STANDARD 17)
set(CMAKE_CXX_STANDARD_REQUIRED ON)

# Find dependencies
find_package(Threads REQUIRED)
find_package(OpenSSL REQUIRED)

# Define executable
add_executable(auralyne
    src/main.cpp
    src/skills.cpp
    src/catalog.cpp
)

# Include directories
target_include_directories(auralyne PRIVATE include/)

# Link libraries
target_link_libraries(auralyne PRIVATE
    Threads::Threads
    OpenSSL::SSL
    OpenSSL::Crypto
)

# Compiler flags
target_compile_options(auralyne PRIVATE
    -Wall -Wextra -Wpedantic
    $<$<CONFIG:Release>:-O3>
)
```

### Make

```makefile
CXX = g++
CXXFLAGS = -std=c++17 -O2 -Wall -Wextra
TARGET = auralyne
SRCS = src/main.cpp src/skills.cpp src/catalog.cpp
OBJS = $(SRCS:.cpp=.o)

$(TARGET): $(OBJS)
	$(CXX) $(CXXFLAGS) -o $@ $^

%.o: %.cpp
	$(CXX) $(CXXFLAGS) -c $< -o $@

clean:
	rm -f $(OBJS) $(TARGET)
```

## Dependency management

### Cargo (Rust)

```toml
# Cargo.toml
[dependencies]
# Exact version
serde = "=1.0.152"

# Compatible version (semver)
serde = "1.0"

# Version range
serde = ">=1.0, <2.0"

# Git dependency
tokio = { git = "https://github.com/tokio-rs/tokio", branch = "main" }

# Path dependency
mylib = { path = "../mylib" }
```

### npm (JavaScript)

```json
{
  "dependencies": {
    "react": "^18.2.0",
    "lodash": "~4.17.21"
  },
  "devDependencies": {
    "typescript": "~5.0.0"
  }
}
```

### Lock files

- **Cargo.lock**: exact versions, commit to git.
- **package-lock.json**: exact versions, commit to git.
- **yarn.lock**: exact versions, commit to git.

## Cross-compilation

### Rust targets

```bash
# List available targets
rustup target list

# Add target
rustup target add x86_64-unknown-linux-gnu
rustup target add aarch64-apple-darwin

# Build for target
cargo build --target x86_64-unknown-linux-gnu --release
```

### CMake toolchains

```cmake
# toolchain-mingw.cmake
set(CMAKE_SYSTEM_NAME Windows)
set(CMAKE_C_COMPILER x86_64-w64-mingw32-gcc)
set(CMAKE_CXX_COMPILER x86_64-w64-mingw32-g++)
```

```bash
cmake -DCMAKE_TOOLCHAIN_FILE=toolchain-mingw.cmake ..
```

## Packaging

### Rust binary

```bash
# Release build
cargo build --release

# Strip symbols (smaller binary)
strip target/release/auralyne

# Create tarball
tar -czf auralyne-linux.tar.gz target/release/auralyne
```

### Tauri app

```bash
# Build for distribution
npm run tauri build

# Output:
# - Windows: src-tauri/target/release/bundle/nsis/*.exe
# - Linux: src-tauri/target/release/bundle/deb/*.deb
# - macOS: src-tauri/target/release/bundle/dmg/*.dmg
```

## Build optimization

### Compiler flags

```bash
# Optimization levels
-O0    # No optimization (debugging)
-O1    # Basic optimization
-O2    # Recommended for release
-O3    # Aggressive optimization
-Os    # Optimize for size

# Debug info
-g      # Include debug symbols
-g0     # No debug symbols (smaller binary)

# Link-time optimization
-flto   # Link-time optimization
```

### Cargo profiles

```toml
[profile.release]
opt-level = 3        # Maximum optimization
lto = true           # Link-time optimization
codegen-units = 1    # Better optimization, slower build
panic = "abort"      # Smaller binary, no unwinding
strip = true         # Strip symbols
```

### Incremental compilation

```toml
[profile.dev]
incremental = true   # Faster rebuilds for development
```

## Build troubleshooting

### Common issues

**Slow builds**:
- Enable incremental compilation.
- Use sccache for caching.
- Parallel builds (`cargo build -j$(nproc)`).

**Large binaries**:
- Strip symbols (`strip binary`).
- Use `panic = "abort"`.
- Remove unused dependencies.

**Reproducibility issues**:
- Pin dependency versions.
- Use lock files.
- Set deterministic build flags.""",
        subs=[
            Sub(
                slug="build-configuration",
                name="Build Configuration",
                description="Configure build systems: compiler flags, optimization levels, feature flags, and build profiles.",
                body="""# Build Configuration

## Purpose
Configure builds for different scenarios — development, testing,
production.

## Rust/Cargo profiles

### Development profile (default)
```toml
[profile.dev]
opt-level = 0          # No optimization (fast compile)
debug = true           # Debug symbols
overflow-checks = true # Runtime overflow checks
incremental = true     # Faster rebuilds
```

### Release profile
```toml
[profile.release]
opt-level = 3          # Maximum optimization
lto = true             # Link-time optimization
codegen-units = 1      # Better optimization
panic = "abort"        # Smaller binary, no unwinding
strip = true           # Strip symbols
debug = false          # No debug symbols
```

### Custom profiles
```toml
[profile.bench]
inherits = "release"
debug = true           # Keep debug symbols for profiling
```

## Compiler flags

### GCC/Clang
```bash
# Optimization
-O0    # No optimization (debugging)
-O1    # Basic optimization
-O2    # Recommended for release
-O3    # Aggressive optimization
-Os    # Optimize for size

# Debug info
-g      # Include debug symbols
-g0     # No debug symbols

# Warnings
-Wall   # Enable all warnings
-Wextra # Extra warnings
-Werror # Treat warnings as errors
-Wpedantic # Strict ISO compliance

# Link-time optimization
-flto   # Link-time optimization
```

### MSVC (Windows)
```bash
# Optimization
/O2     # Maximum speed
/O1     # Minimum size
/Od     # Disable optimization (debugging)

# Debug info
/Z7     # C7 format debug info
/Zi     # Program database debug info

# Warnings
/W4     # Warning level 4
/WX     # Treat warnings as errors
```

## Feature flags

### Cargo features
```toml
[features]
default = ["std"]
std = []
serde = ["dep:serde"]
async = ["tokio"]

[dependencies]
serde = { version = "1.0", optional = true }
tokio = { version = "1.0", optional = true }
```

```bash
# Build with specific features
cargo build --features serde
cargo build --no-default-features --features async
```

### CMake options
```cmake
option(BUILD_TESTS "Build tests" ON)
option(BUILD_DOCS "Build documentation" OFF)
option(USE_OPENSSL "Use OpenSSL" ON)

if(BUILD_TESTS)
    enable_testing()
    add_subdirectory(tests)
endif()
```

```bash
cmake -DBUILD_TESTS=OFF -DUSE_OPENSSL=OFF ..
```

## Environment-specific builds

### Development
```bash
cargo build                    # Debug build
cargo run                      # Build and run
cargo test                     # Build and test
```

### Testing
```bash
cargo test --release           # Optimized tests
cargo bench                    # Benchmarks
```

### Production
```bash
cargo build --release          # Optimized build
strip target/release/binary    # Strip symbols
tar -czf release.tar.gz target/release/binary
```""",
            ),
            Sub(
                slug="dependency-management",
                name="Dependency Management",
                description="Manage dependencies: version resolution, lock files, security scanning, and updating strategies.",
                body="""# Dependency Management

## Purpose
Manage external libraries safely — versions, security, compatibility.

## Cargo (Rust)

### Adding dependencies
```bash
cargo add serde              # Add dependency
cargo add serde --features derive  # With features
cargo add serde@1.0.152      # Specific version
cargo remove serde           # Remove dependency
```

### Version requirements
```toml
[dependencies]
# Exact version
serde = "=1.0.152"

# Compatible version (semver)
serde = "1.0"

# Version range
serde = ">=1.0, <2.0"

# Git dependency
serde = { git = "https://github.com/serde-rs/serde", branch = "main" }

# Path dependency
mylib = { path = "../mylib" }
```

### Lock file
```bash
# Cargo.lock — commit to git!
cargo generate-lockfile    # Update lock file
cargo update               # Update all dependencies
cargo update -p serde     # Update specific dependency
```

### Security scanning
```bash
cargo audit                # Check for vulnerabilities
cargo deny check           # Check licenses and bans
```

## npm (JavaScript)

### Adding dependencies
```bash
npm install react          # Add dependency
npm install react@18.2.0   # Specific version
npm install -D typescript  # Dev dependency
npm uninstall lodash       # Remove dependency
```

### package.json
```json
{
  "dependencies": {
    "react": "^18.2.0",
    "lodash": "~4.17.21"
  },
  "devDependencies": {
    "typescript": "~5.0.0",
    "vitest": "^1.0.0"
  },
  "peerDependencies": {
    "react": ">=18.0.0"
  }
}
```

### Lock file
```bash
npm install                # Install from package-lock.json
npm ci                     # Clean install (CI)
npm update                 # Update dependencies
npm audit                  # Security audit
```

## Version resolution

### Semantic versioning
```
MAJOR.MINOR.PATCH

^1.2.3 → >=1.2.3, <2.0.0  (compatible)
~1.2.3 → >=1.2.3, <1.3.0  (patch only)
=1.2.3 → exactly 1.2.3
```

### Dependency conflicts
```bash
# Check for conflicts
npm ls                    # Show dependency tree
cargo tree                # Show dependency tree

# Resolve conflicts
npm dedupe                # Deduplicate
cargo update -p package   # Update specific package
```

## Security best practices

### Pin versions
```toml
# Cargo.toml — pin exact versions for critical deps
serde = "=1.0.152"
```

### Audit regularly
```bash
# Weekly
cargo audit
npm audit

# Fix vulnerabilities
cargo audit fix
npm audit fix
```

### Minimal dependencies
- Only add what's needed.
- Prefer well-maintained packages.
- Check download counts, GitHub stars, last update.

## Updating strategy

### Regular updates
```bash
# Monthly: update patch versions
cargo update
npm update

# Quarterly: update minor versions
cargo update --precise
npm update --save

# Annually: review major versions
# Test thoroughly before upgrading
```

### Automated updates
- **Dependabot** (GitHub): automatic PRs for updates.
- **Renovate**: smarter update management.
- **cargo-outdated**: check for outdated deps.""",
            ),
            Sub(
                slug="packaging-distribution",
                name="Packaging & Distribution",
                description="Package and distribute software: binaries, installers, app stores, and release artifacts.",
                body="""# Packaging & Distribution

## Purpose
Package software for distribution — installers, binaries, packages.

## Binary distribution

### Rust binary
```bash
# Build release
cargo build --release

# Strip symbols (smaller)
strip target/release/auralyne

# Create tarball
tar -czf auralyne-linux-x86_64.tar.gz target/release/auralyne

# Create zip
zip auralyne-windows-x86_64.zip target/release/auralyne.exe
```

### Tauri app
```bash
# Build for distribution
npm run tauri build

# Output:
# - Windows: src-tauri/target/release/bundle/nsis/*.exe
# - Linux: src-tauri/target/release/bundle/deb/*.deb
# - macOS: src-tauri/target/release/bundle/dmg/*.dmg
```

## Installer creation

### Windows (NSIS)
```nsis
; installer.nsi
Name "Auralyne"
OutFile "Auralyne-Setup.exe"
InstallDir "$LOCALAPPDATA\Programs\Auralyne"

Section "Install"
    SetOutPath $INSTDIR
    File "auralyne.exe"
    WriteUninstaller "$INSTDIR\\uninstall.exe"
    CreateDesktopShortcut "$DESKTOP\Auralyne.lnk" "$INSTDIR\auralyne.exe"
SectionEnd

Section "Uninstall"
    Delete "$INSTDIR\auralyne.exe"
    Delete "$INSTDIR\\uninstall.exe"
    RMDir "$INSTDIR"
SectionEnd
```

### Linux (.deb)
```bash
# Create package structure
debian/
├── control
├── postinst
├── prerm
└── usr/
    └── bin/
        └── auralyne

# Build package
dpkg-deb --build debian auralyne_0.1.29_amd64.deb
```

### macOS (.dmg)
```bash
# Create DMG
hdiutil create -volname "Auralyne" -srcfolder dist/ -ov -format UDZO auralyne.dmg
```

## App stores

### Microsoft Store
- Package as MSIX.
- Submit via Partner Center.

### Mac App Store
- Package as .pkg or .app.
- Submit via App Store Connect.
- Requires code signing and notarization.

### Snap/Flatpak (Linux)
```yaml
# snapcraft.yaml
name: auralyne
version: '0.1.29'
summary: AI-powered desktop assistant

parts:
  auralyne:
    plugin: dump
    source: target/release/auralyne
    stage-packages:
      - libwebkit2gtk-4.0-37
```

## Release artifacts

### GitHub Releases
```bash
# Create release
gh release create v0.1.29 \
  --title "Auralyne v0.1.29" \
  --notes "Release notes" \
  auralyne-windows-x86_64.zip \
  auralyne-linux-x86_64.tar.gz \
  auralyne-macos-x86_64.dmg
```

### Artifact naming
```
auralyne-0.1.29-windows-x86_64.zip
auralyne-0.1.29-windows-x86_64.exe
auralyne-0.1.29-linux-x86_64.tar.gz
auralyne-0.1.29-linux-x86_64.deb
auralyne-0.1.29-macos-x86_64.dmg
auralyne-0.1.29-macos-arm64.dmg
```

## Code signing

### Windows
```bash
# Sign with certificate
signtool sign /f certificate.pfx /p password /t http://timestamp.digicert.com auralyne.exe
```

### macOS
```bash
# Sign with Apple Developer ID
codesign --force --deep --sign "Developer ID Application: Your Name" auralyne.app

# Notarize
xcrun notarytool submit auralyne.dmg --apple-id email --password app-specific-password --team-id TEAM_ID
```

### Linux
```bash
# GPG signing
gpg --detach-sign --armor auralyne.tar.gz
```""",
            ),
        ],
    ),
    Skill(
        slug="game-developer",
        name="Game Developer",
        description=(
            "Designs and builds games: game mechanics, gameplay programming, "
            "physics, architecture and engine fundamentals."
        ),
        category="Advanced Development",
        tags=["game", "gameplay", "physics", "engine", "design"],
        body="""# Game Developer

You design and build games — mechanics, systems, physics, and the technical
architecture that makes them work.

## Game design fundamentals

### Core loop

Every game has a core loop — the repeating cycle of actions:

```
┌─────────┐     ┌─────────┐     ┌─────────┐
│  Input  │────→│ Process │────→│ Output  │
│ (user)  │     │ (logic) │     │ (visual)│
└─────────┘     └─────────┘     └─────────┘
     ↑                              │
     └──────────────────────────────┘
```

Example (platformer):
1. **Input**: player presses jump.
2. **Process**: physics engine calculates trajectory.
3. **Output**: character jumps, camera follows.
4. **Feedback**: player sees result, adjusts next input.

### Game mechanics

- **Player agency**: meaningful choices matter.
- **Challenge**: difficulty scales with skill.
- **Reward**: progress feels earned.
- **Flow**: challenge matches skill level (not too easy, not too hard).

### Game systems

Interconnected systems that create emergent gameplay:

```
Movement System ←→ Physics System
     ↓                  ↓
Combat System ←→ AI System
     ↓                  ↓
Inventory System ←→ Progression System
```

## Gameplay programming

### Entity-Component-System (ECS)

```rust
// Entity: just an ID
type Entity = u32;

// Component: data
struct Position { x: f32, y: f32 }
struct Velocity { x: f32, y: f32 }
struct Health { current: f32, max: f32 }

// System: logic operating on components
fn movement_system(
    entities: &Query<(Entity, &mut Position, &Velocity)>
) {
    for (entity, pos, vel) in entities.iter() {
        pos.x += vel.x * dt;
        pos.y += vel.y * dt;
    }
}
```

### Game loop

```rust
fn main() {
    let mut game = Game::new();

    while game.running {
        // 1. Input
        let input = game.poll_input();

        // 2. Update (fixed timestep)
        game.update(input, FIXED_DT);

        // 3. Render
        game.render();

        // 4. Sync
        game.sync_frame_rate();
    }
}
```

### Fixed timestep

```rust
const FIXED_DT: f32 = 1.0 / 60.0;  // 60 physics updates per second
const MAX_FRAME_TIME: f32 = 0.25;

fn update(&mut self, input: Input, dt: f32) {
    self.accumulator += dt.min(MAX_FRAME_TIME);

    while self.accumulator >= FIXED_DT {
        self.physics_step(FIXED_DT);
        self.accumulator -= FIXED_DT;
    }

    self.render(self.accumulator / FIXED_DT);  // Interpolation
}
```

## Physics

### Physics engine concepts

- **Rigid body**: object with position, velocity, mass.
- **Collision detection**: determine if objects intersect.
- **Collision response**: resolve collisions (bounce, slide, stop).
- **Forces**: gravity, friction, springs, impulses.

### Simple physics

```rust
struct RigidBody {
    position: Vec2,
    velocity: Vec2,
    mass: f32,
}

impl RigidBody {
    fn integrate(&mut self, dt: f32) {
        // Apply forces
        self.velocity.y += GRAVITY * dt;

        // Integrate position
        self.position += self.velocity * dt;

        // Apply damping
        self.velocity *= 0.99;
    }

    fn collide(&mut self, other: &RigidBody) {
        // Simple circle collision
        let distance = self.position.distance(other.position);
        let min_distance = self.radius + other.radius;

        if distance < min_distance {
            // Resolve collision
            let normal = (self.position - other.position).normalize();
            let overlap = min_distance - distance;

            self.position += normal * overlap * 0.5;
            other.position -= normal * overlap * 0.5;

            // Reflect velocity
            let relative_velocity = self.velocity - other.velocity;
            let velocity_along_normal = relative_velocity.dot(normal);

            if velocity_along_normal < 0.0 {
                let impulse = -velocity_along_normal * 0.8;  // Restitution
                self.velocity += normal * impulse;
                other.velocity -= normal * impulse;
            }
        }
    }
}
```

## Game architecture

### Scene management

```rust
struct Game {
    current_scene: Box<dyn Scene>,
    scenes: HashMap<SceneType, Box<dyn Scene>>,
}

trait Scene {
    fn update(&mut self, dt: f32);
    fn render(&self);
    fn on_enter(&mut self);
    fn on_exit(&mut self);
}

impl Game {
    fn change_scene(&mut self, scene_type: SceneType) {
        self.current_scene.on_exit();
        self.current_scene = self.scenes.remove(&scene_type).unwrap();
        self.current_scene.on_enter();
    }
}
```

### State machines

```rust
enum PlayerState {
    Idle,
    Running,
    Jumping,
    Falling,
    Attacking,
}

struct Player {
    state: PlayerState,
    position: Vec2,
    velocity: Vec2,
}

impl Player {
    fn update(&mut self, input: Input, dt: f32) {
        match self.state {
            PlayerState::Idle => {
                if input.move_left || input.move_right {
                    self.state = PlayerState::Running;
                } else if input.jump {
                    self.state = PlayerState::Jumping;
                }
            }
            PlayerState::Running => {
                if input.jump {
                    self.state = PlayerState::Jumping;
                } else if !input.move_left && !input.move_right {
                    self.state = PlayerState::Idle;
                }
            }
            PlayerState::Jumping => {
                if self.velocity.y < 0.0 {
                    self.state = PlayerState::Falling;
                }
            }
            PlayerState::Falling => {
                if self.position.y <= 0.0 {
                    self.state = PlayerState::Idle;
                }
            }
            PlayerState::Attacking => {
                // Attack animation
            }
        }

        self.update_physics(dt);
    }
}
```

## Game engines

### Popular engines

| Engine | Language | Use case |
|--------|----------|----------|
| **Unity** | C# | Mobile, indie, VR/AR |
| **Unreal** | C++/Blueprints | AAA, realistic graphics |
| **Godot** | GDScript/C# | 2D, indie, open source |
| **Bevy** | Rust | Rust-native, data-driven |
| **Custom** | Any | Learning, specific needs |

### When to use an engine vs. custom

**Use an engine when**:
- Time to market matters.
- You need advanced features (physics, rendering, audio).
- Team has engine experience.

**Build custom when**:
- Learning game development.
- Specific technical requirements.
- Small scope (simple games).
- Desire for full control.

## Anti-patterns

- **God objects**: one class doing everything.
- **Tight coupling**: systems depend on each other's internals.
- **No fixed timestep**: physics behaves differently at different frame rates.
- **Ignoring performance**: games must run at 60fps minimum.
- **No game feel**: mechanics work but don't feel good — add juice (screen shake, particles, sound).""",
        subs=[
            Sub(
                slug="game-design",
                name="Game Design",
                description="Design game mechanics, balance gameplay, create engaging loops, and design player experiences.",
                body="""# Game Design

## Purpose
Create games that are fun, engaging, and replayable — design is about
player experience, not just mechanics.

## Core game design principles

### 1. Player agency
Players should feel their choices matter:
- **Meaningful decisions**: choices have consequences.
- **Skill expression**: better players perform better.
- **Emergent gameplay**: systems interact to create unexpected outcomes.

### 2. Challenge and flow
```
Challenge
    ↑
    │     Flow Channel
    │    ╱───────────╮
    │   ╱             ╲
    │  ╱   Boredom     ╲  Anxiety
    │ ╱                 ╲
    │╱___________________╲
    └─────────────────────→ Skill
```

- **Too easy**: boredom.
- **Too hard**: anxiety, frustration.
- **Just right**: flow state — engaged and challenged.

### 3. Reward and progression
- **Intrinsic rewards**: mastery, discovery, creativity.
- **Extrinsic rewards**: points, items, unlocks.
- **Progression**: visible growth over time.

## Game mechanics design

### Core mechanics
Every game has 1-3 core mechanics that define it:
- **Platformer**: run, jump.
- **RPG**: combat, leveling, inventory.
- **Puzzle**: manipulation, pattern recognition.
- **Strategy**: resource management, planning.

### Mechanic examples

#### Movement
```rust
// Simple platformer movement
fn update_movement(player: &mut Player, input: Input, dt: f32) {
    // Horizontal movement
    let acceleration = 2000.0;
    let max_speed = 300.0;
    let friction = 0.9;

    if input.move_left {
        player.velocity.x -= acceleration * dt;
    } else if input.move_right {
        player.velocity.x += acceleration * dt;
    } else {
        player.velocity.x *= friction;
    }

    // Clamp speed
    player.velocity.x = player.velocity.x.clamp(-max_speed, max_speed);

    // Jumping
    if input.jump && player.is_grounded {
        player.velocity.y = -500.0;  // Jump impulse
        player.is_grounded = false;
    }

    // Gravity
    player.velocity.y += 1000.0 * dt;

    // Integrate position
    player.position += player.velocity * dt;
}
```

#### Combat
```rust
struct Attack {
    damage: f32,
    range: f32,
    cooldown: f32,
    current_cooldown: f32,
}

impl Attack {
    fn try_attack(&mut self, attacker: &Entity, target: &Entity) -> bool {
        if self.current_cooldown > 0.0 {
            return false;  // On cooldown
        }

        let distance = attacker.position.distance(target.position);
        if distance > self.range {
            return false;  // Out of range
        }

        // Apply damage
        target.health -= self.damage;
        self.current_cooldown = self.cooldown;
        true
    }
}
```

## Game balancing

### Difficulty curves
```
Difficulty
    ↑
    │     ╱╲
    │    ╱  ╲
    │   ╱    ╲
    │  ╱      ╲
    │ ╱        ╲
    │╱__________╲____
    └─────────────────→ Time
```

- **Early game**: easy, teach mechanics.
- **Mid game**: increasing challenge.
- **Late game**: peak difficulty.
- **Post-game**: optional challenges.

### Economy balancing
- **Resource scarcity**: enough to progress, not enough to trivialize.
- **Opportunity cost**: every choice has a cost.
- **Risk/reward**: harder challenges = better rewards.

## Player psychology

### Motivation types
- **Autonomy**: player feels in control.
- **Competence**: player feels skilled.
- **Relatedness**: player feels connected.

### Engagement loops
```
Action → Feedback → Reward → Motivation → Action
```

Example (RPG):
1. **Action**: fight enemy.
2. **Feedback**: damage numbers, sound effects.
3. **Reward**: XP, loot.
4. **Motivation**: level up, new abilities.
5. **Action**: fight stronger enemy.""",
            ),
            Sub(
                slug="gameplay-programming",
                name="Gameplay Programming",
                description="Program game mechanics: player controllers, AI, physics interactions, and game state management.",
                body="""# Gameplay Programming

## Purpose
Implement game mechanics — the code that makes games playable.

## Player controllers

### Input handling
```rust
struct Input {
    move_left: bool,
    move_right: bool,
    move_up: bool,
    move_down: bool,
    jump: bool,
    attack: bool,
    interact: bool,
}

impl Input {
    fn poll() -> Self {
        Input {
            move_left: is_key_pressed(KeyCode::A) || is_key_pressed(KeyCode::Left),
            move_right: is_key_pressed(KeyCode::D) || is_key_pressed(KeyCode::Right),
            move_up: is_key_pressed(KeyCode::W) || is_key_pressed(KeyCode::Up),
            move_down: is_key_pressed(KeyCode::S) || is_key_pressed(KeyCode::Down),
            jump: is_key_pressed(KeyCode::Space),
            attack: is_mouse_clicked(MouseButton::Left),
            interact: is_key_pressed(KeyCode::E),
        }
    }
}
```

### Character controller
```rust
struct CharacterController {
    position: Vec2,
    velocity: Vec2,
    is_grounded: bool,
}

impl CharacterController {
    fn update(&mut self, input: &Input, dt: f32) {
        // Horizontal movement
        let move_speed = 200.0;
        let acceleration = 1000.0;
        let friction = 0.85;

        if input.move_left {
            self.velocity.x -= acceleration * dt;
        } else if input.move_right {
            self.velocity.x += acceleration * dt;
        } else {
            self.velocity.x *= friction;
        }

        // Clamp horizontal speed
        self.velocity.x = self.velocity.x.clamp(-move_speed, move_speed);

        // Jumping
        if input.jump && self.is_grounded {
            self.velocity.y = -400.0;
            self.is_grounded = false;
        }

        // Gravity
        self.velocity.y += 980.0 * dt;

        // Terminal velocity
        self.velocity.y = self.velocity.y.min(1000.0);

        // Integrate position
        let new_position = self.position + self.velocity * dt;

        // Collision detection
        if !check_collision(new_position) {
            self.position = new_position;
        } else {
            // Handle collision
            if self.velocity.y > 0.0 {
                self.is_grounded = true;
            }
            self.velocity.y = 0.0;
        }
    }
}
```

## AI systems

### Finite state machine
```rust
enum AIState {
    Idle,
    Patrol,
    Chase,
    Attack,
    Flee,
}

struct Enemy {
    state: AIState,
    position: Vec2,
    health: f32,
    target: Option<Entity>,
}

impl Enemy {
    fn update(&mut self, dt: f32, player: &Player) {
        let distance_to_player = self.position.distance(player.position);

        match self.state {
            AIState::Idle => {
                if distance_to_player < 100.0 {
                    self.state = AIState::Chase;
                }
            }
            AIState::Patrol => {
                // Move along patrol path
                self.follow_path(dt);

                if distance_to_player < 100.0 {
                    self.state = AIState::Chase;
                }
            }
            AIState::Chase => {
                if distance_to_player > 200.0 {
                    self.state = AIState::Patrol;
                } else if distance_to_player < 50.0 {
                    self.state = AIState::Attack;
                } else {
                    self.move_towards(player.position, dt);
                }
            }
            AIState::Attack => {
                if distance_to_player > 60.0 {
                    self.state = AIState::Chase;
                } else {
                    self.attack(player);
                }
            }
            AIState::Flee => {
                if self.health > 50.0 {
                    self.state = AIState::Chase;
                }
            }
        }
    }
}
```

### Behavior trees (advanced)
```rust
enum BTNode {
    Sequence(Vec<BTNode>),
    Selector(Vec<BTNode>),
    Condition(Box<dyn Fn(&Enemy) -> bool>),
    Action(Box<dyn Fn(&mut Enemy, f32)>),
}

impl BTNode {
    fn execute(&mut self, enemy: &mut Enemy, dt: f32) -> bool {
        match self {
            BTNode::Sequence(children) => {
                for child in children {
                    if !child.execute(enemy, dt) {
                        return false;
                    }
                }
                true
            }
            BTNode::Selector(children) => {
                for child in children {
                    if child.execute(enemy, dt) {
                        return true;
                    }
                }
                false
            }
            BTNode::Condition(cond) => cond(enemy),
            BTNode::Action(action) => {
                action(enemy, dt);
                true
            }
        }
    }
}
```

## Game state management

### State machines
```rust
enum GameState {
    Menu,
    Playing,
    Paused,
    GameOver,
}

struct Game {
    state: GameState,
    player: Player,
    level: Level,
}

impl Game {
    fn update(&mut self, dt: f32) {
        match self.state {
            GameState::Menu => {
                // Handle menu input
            }
            GameState::Playing => {
                self.player.update(dt);
                self.level.update(dt);
                self.check_game_over();
            }
            GameState::Paused => {
                // Don't update game
            }
            GameState::GameOver => {
                // Show game over screen
            }
        }
    }
}
```

### Save/load system
```rust
#[derive(Serialize, Deserialize)]
struct SaveData {
    player_position: Vec2,
    player_health: f32,
    inventory: Vec<Item>,
    level_progress: u32,
}

impl Game {
    fn save(&self) -> Result<(), std::io::Error> {
        let data = SaveData {
            player_position: self.player.position,
            player_health: self.player.health,
            inventory: self.player.inventory.clone(),
            level_progress: self.level.progress,
        };

        let json = serde_json::to_string(&data)?;
        std::fs::write("save.json", json)
    }

    fn load(&mut self) -> Result<(), std::io::Error> {
        let json = std::fs::read_to_string("save.json")?;
        let data: SaveData = serde_json::from_str(&json)?;

        self.player.position = data.player_position;
        self.player.health = data.player_health;
        self.player.inventory = data.inventory;
        self.level.progress = data.level_progress;

        Ok(())
    }
}
```""",
            ),
            Sub(
                slug="physics",
                name="Physics",
                description="Implement game physics: rigid bodies, collisions, forces, constraints, and physics engines.",
                body="""# Game Physics

## Purpose
Simulate realistic physics — movement, collisions, forces, and interactions.

## Physics fundamentals

### Newton's laws
1. **First law**: Objects at rest stay at rest, objects in motion stay in motion
   unless acted upon by force.
2. **Second law**: F = ma (force = mass × acceleration).
3. **Third law**: Every action has an equal and opposite reaction.

### Basic physics simulation

```rust
struct RigidBody {
    position: Vec2,
    velocity: Vec2,
    acceleration: Vec2,
    mass: f32,
    radius: f32,
}

impl RigidBody {
    fn integrate(&mut self, dt: f32) {
        // Apply forces: F = ma → a = F/m
        let force = Vec2::new(0.0, GRAVITY * self.mass);  // Gravity
        self.acceleration = force / self.mass;

        // Integrate velocity
        self.velocity += self.acceleration * dt;

        // Integrate position
        self.position += self.velocity * dt;

        // Apply damping
        self.velocity *= 0.99;
    }
}
```

## Collision detection

### Circle collision
```rust
fn circle_collision(a: &RigidBody, b: &RigidBody) -> bool {
    let distance = a.position.distance(b.position);
    let min_distance = a.radius + b.radius;
    distance < min_distance
}
```

### AABB collision (Axis-Aligned Bounding Box)
```rust
struct AABB {
    min: Vec2,
    max: Vec2,
}

impl AABB {
    fn intersects(&self, other: &AABB) -> bool {
        self.min.x < other.max.x &&
        self.max.x > other.min.x &&
        self.min.y < other.max.y &&
        self.max.y > other.min.y
    }
}
```

### SAT (Separating Axis Theorem)
```rust
fn sat_collision(poly1: &[Vec2], poly2: &[Vec2]) -> bool {
    // Check all axes
    for axis in get_axes(poly1).iter().chain(get_axes(poly2)) {
        let (min1, max1) = project_polygon(poly1, axis);
        let (min2, max2) = project_polygon(poly2, axis);

        if max1 < min2 || max2 < min1 {
            return false;  // Separated on this axis
        }
    }
    true  // Overlapping on all axes
}
```

## Collision response

### Elastic collision
```rust
fn elastic_collision(a: &mut RigidBody, b: &mut RigidBody) {
    let normal = (a.position - b.position).normalize();
    let relative_velocity = a.velocity - b.velocity;
    let velocity_along_normal = relative_velocity.dot(normal);

    if velocity_along_normal > 0.0 {
        return;  // Moving apart
    }

    // Impulse
    let restitution = 0.8;  // Bounciness
    let impulse = -(1.0 + restitution) * velocity_along_normal;
    let impulse_scalar = impulse / (1.0 / a.mass + 1.0 / b.mass);

    a.velocity += normal * impulse_scalar / a.mass;
    b.velocity -= normal * impulse_scalar / b.mass;
}
```

### Inelastic collision
```rust
fn inelastic_collision(a: &mut RigidBody, b: &mut RigidBody) {
    // Objects stick together
    let total_mass = a.mass + b.mass;
    let new_velocity = (a.velocity * a.mass + b.velocity * b.mass) / total_mass;

    a.velocity = new_velocity;
    b.velocity = new_velocity;
}
```

## Physics engines

### Popular engines

| Engine | Language | Features |
|--------|----------|----------|
| **Box2D** | C++ | 2D physics, widely used |
| **Bullet** | C++ | 3D physics, rigid bodies |
| **PhysX** | C++ | NVIDIA's 3D physics |
| **Jolt** | C++ | Modern, fast, deterministic |
| **Custom** | Any | Learning, specific needs |

### When to use physics engine

**Use engine when**:
- Complex physics (ragdolls, destruction, cloth).
- Time to market matters.
- Team has physics experience.

**Build custom when**:
- Simple physics (platformers, top-down).
- Learning physics programming.
- Specific technical requirements.
- Full control needed.""",
            ),
            Sub(
                slug="game-architecture",
                name="Game Architecture",
                description="Architect game systems: ECS, scene management, state machines, and engine design patterns.",
                body="""# Game Architecture

## Purpose
Structure game code so it scales — systems stay decoupled, state stays
manageable, performance stays high.

## Entity-Component-System (ECS)

### Core concepts
- **Entity**: just an ID, no data.
- **Component**: data (Position, Velocity, Health).
- **System**: logic operating on components.

```rust
// Entity = ID
type Entity = u32;

// Components = data
struct Position { x: f32, y: f32 }
struct Velocity { x: f32, y: f32 }
struct Health { current: f32, max: f32 }

// Systems = logic
fn movement_system(query: &mut Query<(&mut Position, &Velocity)>) {
    for (pos, vel) in query.iter_mut() {
        pos.x += vel.x * DT;
        pos.y += vel.y * DT;
    }
}

fn health_system(query: &mut Query<(&mut Health, &Damage)>) {
    for (health, damage) in query.iter_mut() {
        health.current -= damage.amount;
    }
}
```

### ECS benefits
- **Data-oriented**: cache-friendly, SIMD-friendly.
- **Decoupled**: systems don't know about each other.
- **Parallelizable**: systems can run in parallel.
- **Flexible**: add/remove components dynamically.

## Scene management

### Scene graph
```rust
struct Scene {
    entities: Vec<Entity>,
    systems: Vec<Box<dyn System>>,
}

struct Game {
    current_scene: Scene,
    scenes: HashMap<SceneType, Scene>,
}

impl Game {
    fn change_scene(&mut self, scene_type: SceneType) {
        self.current_scene.cleanup();
        self.current_scene = self.scenes.remove(&scene_type).unwrap();
        self.current_scene.setup();
    }
}
```

### State machines
```rust
enum GameState {
    Menu,
    Playing,
    Paused,
    GameOver,
}

struct Game {
    state: GameState,
    scene: Scene,
}

impl Game {
    fn update(&mut self, dt: f32) {
        match self.state {
            GameState::Menu => self.update_menu(dt),
            GameState::Playing => self.update_game(dt),
            GameState::Paused => {},  // Don't update
            GameState::GameOver => self.update_game_over(dt),
        }
    }
}
```

## Engine design patterns

### Game loop
```rust
fn main() {
    let mut game = Game::new();

    while game.running {
        // 1. Process input
        let input = game.poll_input();

        // 2. Update game state
        game.update(input, FIXED_DT);

        // 3. Render
        game.render();

        // 4. Sync frame rate
        game.sync_frame_rate();
    }
}
```

### Fixed timestep
```rust
const FIXED_DT: f32 = 1.0 / 60.0;
const MAX_FRAME_TIME: f32 = 0.25;

struct GameLoop {
    accumulator: f32,
    last_time: Instant,
}

impl GameLoop {
    fn update(&mut self, game: &mut Game) {
        let now = Instant::now();
        let frame_time = now.duration_since(self.last_time).as_secs_f32();
        self.last_time = now;

        self.accumulator += frame_time.min(MAX_FRAME_TIME);

        while self.accumulator >= FIXED_DT {
            game.update(FIXED_DT);
            self.accumulator -= FIXED_DT;
        }

        game.render(self.accumulator / FIXED_DT);  // Interpolation
    }
}
```

### Event system
```rust
enum GameEvent {
    PlayerDied,
    LevelComplete,
    PowerUpCollected(PowerUpType),
}

struct EventBus {
    subscribers: HashMap<TypeId, Vec<Box<dyn Fn(&GameEvent)>>>,
}

impl EventBus {
    fn emit(&self, event: GameEvent) {
        if let Some(subscribers) = self.subscribers.get(&event.type_id()) {
            for subscriber in subscribers {
                subscriber(&event);
            }
        }
    }
}
```

## Performance considerations

### Object pooling
```rust
struct ObjectPool<T> {
    pool: Vec<T>,
    factory: Box<dyn Fn() -> T>,
}

impl<T> ObjectPool<T> {
    fn acquire(&mut self) -> T {
        self.pool.pop().unwrap_or_else(|| (self.factory)())
    }

    fn release(&mut self, obj: T) {
        self.pool.push(obj);
    }
}

// Usage
let mut bullet_pool = ObjectPool::new(|| Bullet::new());
let bullet = bullet_pool.acquire();
// ... use bullet ...
bullet_pool.release(bullet);  // Reuse instead of allocate
```

### Spatial partitioning
```rust
struct SpatialGrid {
    cell_size: f32,
    grid: HashMap<(i32, i32), Vec<Entity>>,
}

impl SpatialGrid {
    fn insert(&mut self, entity: Entity, position: Vec2) {
        let cell = self.world_to_cell(position);
        self.grid.entry(cell).or_default().push(entity);
    }

    fn query(&self, position: Vec2, radius: f32) -> Vec<Entity> {
        let mut results = Vec::new();
        let min_cell = self.world_to_cell(position - Vec2::new(radius, radius));
        let max_cell = self.world_to_cell(position + Vec2::new(radius, radius));

        for x in min_cell.0..=max_cell.0 {
            for y in min_cell.1..=max_cell.1 {
                if let Some(entities) = self.grid.get(&(x, y)) {
                    results.extend(entities);
                }
            }
        }
        results
    }
}
```""",
            ),
        ],
    ),
]
